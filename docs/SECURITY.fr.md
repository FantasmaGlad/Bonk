# Sécurité

Bonk écrit sur des disques entiers : une faille peut détruire des données. [English version](SECURITY.md)

Signalez une faille en privé, jamais dans un ticket public : par un [signalement privé GitHub](https://github.com/FantasmaGlad/Bonk/security/advisories/new), ou par un courriel chiffré à security@bonk-os.app. Indiquez la version, le système, les étapes et l'effet.

Récupérez la clé et vérifiez son empreinte avant de chiffrer :

```bash
gpg --locate-keys security@bonk-os.app
gpg --fingerprint security@bonk-os.app
```

`A782 AC57 321A 862C 2ED8  F0FB 34F1 5332 E2A0 7A30`

Les objectifs sont un accusé de réception sous 7 jours, une première évaluation sous 30 jours et une divulgation avec le correctif sous 90 jours. Ce sont des objectifs, pas des engagements. Vous êtes informé de la publication du correctif et cité dans l'avis de sécurité, sauf si vous demandez à ne pas l'être.

La politique couvre chaque dépôt et service de Bonk : la dernière version de Bonk (fenêtre, ligne de commande, application Android), le catalogue d'images et sa signature sur catalog.bonk-os.app, les dépôts de paquets et les scripts d'installation sur packages.bonk-os.app, les sites bonk-os.app, docs.bonk-os.app et security.bonk-os.app, le dépôt Homebrew, le dépôt Gentoo, les copies GitLab sur gitlab.com/FantasmaGlad, et les workflows de chaque dépôt avec leurs secrets.

Hors du périmètre : les versions antérieures, les systèmes que Bonk écrit (à signaler à leurs éditeurs), le déni de service contre les hébergeurs, l'ingénierie sociale, et les résultats de scanners automatiques sans effet démontré. La recherche de bonne foi est bienvenue ; ses règles, et ce qu'un signalement doit contenir, sont dans la [politique complète](https://docs.bonk-os.app/docs/SECURITY.html), en anglais.
