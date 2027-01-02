// SPDX-License-Identifier: MIT
// SPDX-FileCopyrightText: 2026 FantasmaGlad

use std::cell::RefCell;

use super::super::load::*;
use super::*;
use crate::Caches;

type Outcome = Result<(), Box<dyn std::error::Error>>;
type Served = Result<Vec<u8>, String>;

struct Publications {
    key: Ed25519KeyPair,
    public: [u8; 32],
    dir: TempDir,
    asked: RefCell<Vec<Caches>>,
}

impl Publications {
    fn new(name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let (key, public) = pair(1)?;
        Ok(Self {
            key,
            public,
            dir: TempDir::new(name),
            asked: RefCell::default(),
        })
    }

    fn published(&self, sequence: u64) -> Pair {
        self.published_until(sequence, NOW + 10)
    }

    fn published_until(&self, sequence: u64, expires: u64) -> Pair {
        let bytes = manifest(sequence, expires, &debian());
        let signature = self.key.sign(&bytes).as_ref().to_vec();
        (bytes, signature)
    }

    fn across(&self, manifest: u64, signature: u64) -> Pair {
        (self.published(manifest).0, self.published(signature).1)
    }

    fn read_at(&self, now: u64, serve: impl Fn(&str, Caches) -> Served) -> Read {
        let fetch = |url: &str, limit: u64, caches: Caches| {
            assert_eq!(limit, MANIFEST_LIMIT);
            self.asked.borrow_mut().push(caches);
            serve(url, caches)
        };
        load("https://c/", &self.dir.0, now, &[self.public], &fetch)
    }

    fn read(&self, first: &Pair, again: &Pair) -> Read {
        self.read_at(NOW, |url, caches| {
            let (manifest, signature) = if caches == Caches::Allowed {
                first
            } else {
                again
            };
            Ok(if url.ends_with(".sig") {
                signature.clone()
            } else {
                manifest.clone()
            })
        })
    }
}

impl Publications {
    fn left_by_0_1_17(&self, sequence: u64) -> std::io::Result<()> {
        let (manifest, signature) = self.published(sequence);
        fs::create_dir_all(&self.dir.0)?;
        fs::write(self.dir.0.join("catalog.json"), manifest)?;
        fs::write(self.dir.0.join("catalog.json.sig"), signature)?;
        fs::write(self.dir.0.join("seen"), sequence.to_string())
    }

    fn files(&self) -> std::io::Result<Vec<String>> {
        let mut names = fs::read_dir(&self.dir.0)?
            .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        names.sort_unstable();
        Ok(names)
    }
}

type Pair = (Vec<u8>, Vec<u8>);
type Read = Result<Loaded, CatalogError>;

fn shown(read: Read) -> Result<(u64, Option<SavedReason>), CatalogError> {
    read.map(|loaded| (loaded.catalog.sequence, loaded.saved))
}

#[test]
fn files_of_two_publications_are_read_once_more_around_the_caches() -> Outcome {
    let site = Publications::new("across")?;
    let read = site.read(&site.across(6, 5), &site.published(6));
    assert_eq!(shown(read), Ok((6, None)));
    assert_eq!(
        *site.asked.borrow(),
        [
            Caches::Allowed,
            Caches::Allowed,
            Caches::Bypassed,
            Caches::Bypassed
        ]
    );
    Ok(())
}

#[test]
fn files_still_apart_leave_the_saved_copy_and_say_so() -> Outcome {
    let site = Publications::new("apart")?;
    let (five, apart) = (site.published(5), site.across(6, 5));
    assert_eq!(shown(site.read(&five, &five)), Ok((5, None)));
    let read = site.read(&apart, &apart);
    assert_eq!(shown(read), Ok((5, Some(SavedReason::Refused))));
    assert_eq!(site.asked.borrow().len(), 6);
    Ok(())
}

#[test]
fn an_older_publication_leaves_the_saved_copy() -> Outcome {
    let site = Publications::new("older")?;
    let (six, five) = (site.published(6), site.published(5));
    assert_eq!(shown(site.read(&six, &six)), Ok((6, None)));
    let read = site.read(&five, &five);
    assert_eq!(shown(read), Ok((6, Some(SavedReason::Refused))));
    Ok(())
}

#[test]
fn a_forged_catalog_is_never_shown_nor_kept() -> Outcome {
    let site = Publications::new("forged")?;
    let mut forged = site.published(6);
    forged.0[20] ^= 1;
    assert_eq!(
        site.read(&forged, &forged),
        Err(CatalogError::BadSignature),
        "without a copy, the refusal is the answer"
    );
    let cut = |_: &str, _: Caches| Err("cut".to_owned());
    assert!(matches!(
        site.read_at(NOW, cut),
        Err(CatalogError::Unavailable(_))
    ));
    let five = site.published(5);
    site.read(&five, &five)?;
    let read = site.read(&forged, &forged);
    assert_eq!(shown(read), Ok((5, Some(SavedReason::Refused))));
    let expired = site.read_at(NOW + 10, |url, _| {
        Ok(if url.ends_with(".sig") {
            forged.1.clone()
        } else {
            forged.0.clone()
        })
    });
    assert_eq!(expired, Err(CatalogError::BadSignature));
    Ok(())
}

#[test]
fn a_refusal_stays_a_refusal_when_the_second_read_is_cut() -> Outcome {
    let site = Publications::new("second-cut")?;
    let apart = site.across(6, 5);
    let half = |url: &str, caches: Caches| match caches {
        Caches::Bypassed => Err("cut".to_owned()),
        Caches::Allowed if url.ends_with(".sig") => Ok(apart.1.clone()),
        Caches::Allowed => Ok(apart.0.clone()),
    };
    assert_eq!(site.read_at(NOW, half), Err(CatalogError::BadSignature));
    Ok(())
}

#[test]
fn a_newer_format_is_said_at_once_and_never_hidden_by_the_copy() -> Outcome {
    let site = Publications::new("newer-format")?;
    let five = site.published(5);
    site.read(&five, &five)?;
    let bytes = br#"{"schema_version":3}"#.to_vec();
    let signature = site.key.sign(&bytes).as_ref().to_vec();
    let newer = (bytes, signature);
    let read = site.read(&newer, &newer);
    assert_eq!(read, Err(CatalogError::UnsupportedVersion(3)));
    assert_eq!(site.asked.borrow().len(), 4, "no second read");
    Ok(())
}

#[test]
fn without_network_the_copy_serves_until_it_expires() -> Outcome {
    let site = Publications::new("cut")?;
    let cut = |_: &str, _: Caches| Err("cut".to_owned());
    let five = site.published(5);
    let received = site.read(&five, &five)?;
    let read = site.read_at(NOW, cut);
    assert_eq!(shown(read), Ok((5, Some(SavedReason::NotReceived))));
    let kept = |now| saved(&site.dir.0, now, &[site.public]);
    assert_eq!(kept(NOW)?, received.catalog);
    for expired in [site.read_at(NOW + 10, cut).err(), kept(NOW + 10).err()] {
        assert!(matches!(expired, Some(CatalogError::Expired { .. })));
    }
    Ok(())
}

#[test]
fn the_copy_is_one_file_and_a_damaged_one_is_refused() -> Outcome {
    let site = Publications::new("one-file")?;
    let five = site.published(5);
    site.read(&five, &five)?;
    assert_eq!(site.files()?, ["catalog.lock", "catalog.signed"]);
    let copy = site.dir.0.join("catalog.signed");
    let mut bytes = fs::read(&copy)?;
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&copy, bytes)?;
    assert_eq!(
        saved(&site.dir.0, NOW, &[site.public]),
        Err(CatalogError::BadSignature)
    );
    Ok(())
}

#[test]
fn copies_written_at_the_same_time_never_mix() -> Outcome {
    let site = Publications::new("same-time")?;
    let [one, other] = [10, 20].map(|days| site.published_until(5, NOW + days));
    let (dir, public) = (&site.dir.0, site.public);
    std::thread::scope(|scope| {
        for pair in [&one, &other, &one, &other] {
            scope.spawn(move || {
                let fetch = |url: &str, _: u64, _: Caches| {
                    Ok(if url.ends_with(".sig") {
                        pair.1.clone()
                    } else {
                        pair.0.clone()
                    })
                };
                for _ in 0..50 {
                    let _ = load("https://c/", dir, NOW, &[public], &fetch);
                    let kept = saved(dir, NOW, &[public]);
                    assert_ne!(kept.err(), Some(CatalogError::BadSignature));
                }
            });
        }
    });
    Ok(())
}

#[test]
fn the_copy_of_0_1_17_serves_offline() -> Outcome {
    let site = Publications::new("former")?;
    site.left_by_0_1_17(5)?;
    let read = site.read_at(NOW, |_, _| Err("cut".to_owned()));
    assert_eq!(shown(read), Ok((5, Some(SavedReason::NotReceived))));
    assert_eq!(saved(&site.dir.0, NOW, &[site.public])?.sequence, 5);
    Ok(())
}

#[test]
fn an_older_publication_is_refused_after_0_1_17_too() -> Outcome {
    let site = Publications::new("former-floor")?;
    site.left_by_0_1_17(6)?;
    let five = site.published(5);
    let read = site.read(&five, &five);
    assert_eq!(shown(read), Ok((6, Some(SavedReason::Refused))));
    fs::remove_file(site.dir.0.join("catalog.json"))?;
    assert_eq!(
        site.read(&five, &five),
        Err(CatalogError::Rollback {
            sequence: 5,
            seen: 6
        })
    );
    Ok(())
}

#[test]
fn the_files_of_0_1_17_go_once_the_new_copy_is_written() -> Outcome {
    let site = Publications::new("former-files")?;
    site.left_by_0_1_17(5)?;
    let six = site.published(6);
    let blocked = site.dir.0.join("catalog.signed");
    fs::create_dir(&blocked)?;
    assert_eq!(shown(site.read(&six, &six)), Ok((6, None)));
    assert!(site.files()?.contains(&"seen".to_owned()), "nothing saved");
    fs::remove_dir(&blocked)?;
    assert_eq!(shown(site.read(&six, &six)), Ok((6, None)));
    assert_eq!(site.files()?, ["catalog.lock", "catalog.signed"]);
    assert_eq!(saved(&site.dir.0, NOW, &[site.public])?.sequence, 6);
    Ok(())
}

#[test]
fn a_damaged_new_copy_leaves_the_one_of_0_1_17() -> Outcome {
    let site = Publications::new("former-behind-damaged")?;
    site.left_by_0_1_17(5)?;
    fs::write(site.dir.0.join("catalog.signed"), [0; 80])?;
    assert_eq!(saved(&site.dir.0, NOW, &[site.public])?.sequence, 5);
    Ok(())
}

#[test]
fn the_sequence_of_a_forged_copy_closes_nothing() -> Outcome {
    let site = Publications::new("forged-sequence")?;
    fs::create_dir_all(&site.dir.0)?;
    let copy = [vec![0; 64], site.published(99).0].concat();
    fs::write(site.dir.0.join("catalog.signed"), copy)?;
    let five = site.published(5);
    assert_eq!(shown(site.read(&five, &five)), Ok((5, None)));
    Ok(())
}

#[test]
fn a_newer_copy_saved_during_the_read_is_never_overwritten() -> Outcome {
    let site = Publications::new("newer-meanwhile")?;
    let (six, seven) = (site.published(6), site.published(7));
    let served = |url: &str, pair: &Pair| {
        Ok(if url.ends_with(".sig") {
            pair.1.clone()
        } else {
            pair.0.clone()
        })
    };
    let read = site.read_at(NOW, |url, _| {
        if url.ends_with(".sig") {
            let other = |url: &str, _: u64, _: Caches| served(url, &seven);
            load("https://c/", &site.dir.0, NOW, &[site.public], &other)
                .map_err(|error| error.to_string())?;
        }
        served(url, &six)
    });
    assert_eq!(shown(read), Ok((6, None)));
    assert_eq!(saved(&site.dir.0, NOW, &[site.public])?.sequence, 7);
    Ok(())
}

#[test]
fn the_comparison_and_the_renaming_are_one_step_between_processes() -> Outcome {
    let site = Publications::new("one-step")?;
    let (six, seven) = (site.published(6), site.published(7));
    fs::create_dir_all(&site.dir.0)?;
    let held = fs::File::create(site.dir.0.join("catalog.lock"))?;
    held.lock()?;
    let (dir, public) = (&site.dir.0, site.public);
    let (asked, received) = std::sync::mpsc::channel();
    let reader = std::thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let fetch = |url: &str, _: u64, _: Caches| {
                let signature = url.ends_with(".sig");
                let _ = asked.send(signature);
                Ok(if signature { &six.1 } else { &six.0 }.clone())
            };
            load("https://c/", dir, NOW, &[public], &fetch)
        });
        while received.recv() == Ok(false) {}
        std::thread::sleep(std::time::Duration::from_millis(200));
        let copy = [seven.1.as_slice(), &seven.0].concat();
        assert!(!dir.join("catalog.signed").exists(), "written meanwhile");
        fs::write(dir.join("catalog.signed"), copy)?;
        drop(held);
        reader.join().map_err(|_| std::io::Error::other("panic"))
    })?;
    assert_eq!(shown(reader), Ok((6, None)));
    assert_eq!(saved(dir, NOW, &[public])?.sequence, 7);
    Ok(())
}

#[test]
fn provisional_files_left_by_a_killed_process_are_removed() -> Outcome {
    let site = Publications::new("swept")?;
    let icons = site.dir.0.join("icons");
    fs::create_dir_all(&icons)?;
    let (left, running) = (icons.join("a.1-0.part"), icons.join("b.2-0.part"));
    for partial in [&left, &running] {
        fs::write(partial, b"half")?;
    }
    fs::File::options()
        .write(true)
        .open(&left)?
        .set_modified(std::time::UNIX_EPOCH)?;
    let five = site.published(5);
    site.read(&five, &five)?;
    assert!(!left.exists() && running.exists());
    Ok(())
}

#[test]
fn a_catalog_without_its_signature_is_not_received_and_not_refused() -> Outcome {
    let site = Publications::new("half-received")?;
    let five = site.published(5);
    site.read(&five, &five)?;
    let asked = site.asked.borrow().len();
    let read = site.read_at(NOW, |url, _| {
        if url.ends_with(".sig") {
            Err("404".to_owned())
        } else {
            Ok(five.0.clone())
        }
    });
    assert_eq!(shown(read), Ok((5, Some(SavedReason::NotReceived))));
    assert_eq!(site.asked.borrow().len(), asked + 2, "read once");
    Ok(())
}

#[test]
fn a_frozen_process_holding_the_copy_never_holds_the_catalog() -> Outcome {
    let site = Publications::new("frozen")?;
    let (manifest, signature) = site.published(5);
    fs::create_dir_all(&site.dir.0)?;
    let held = fs::File::create(site.dir.0.join("catalog.lock"))?;
    held.lock()?;
    let (dir, public) = (site.dir.0.clone(), site.public);
    let (read, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let fetch = |url: &str, _: u64, _: Caches| {
            let signed = url.ends_with(".sig");
            Ok(if signed { &signature } else { &manifest }.clone())
        };
        let _ = read.send(shown(load("https://c/", &dir, NOW, &[public], &fetch)));
    });
    let read = received.recv_timeout(std::time::Duration::from_secs(30))?;
    assert_eq!(read, Ok((5, None)));
    assert_eq!(site.files()?, ["catalog.lock"], "nothing written unlocked");
    drop(held);
    Ok(())
}
