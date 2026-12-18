# MIRA Copilot

Compagnon indépendant et gratuit pour Star Citizen, sans affiliation, soutien ni validation de RSI ou de Cloud Imperium Games. Le client Windows x64 est écrit en Rust avec GPUI Kit. Le serveur Rust autonome existe pour Linux x86-64 et Windows x64. Les deux embarquent SQLite.

## Essayer sur un deuxième écran

Extrayez l’archive du client et lancez `mira-client.exe`. Au premier lancement, **Démo** affiche des données fictives hors ligne. Dans **Escouade**, sélectionnez SOS puis Prêt. Dans **Ordres**, choisissez Orion puis Se regrouper et Transmettre. Le bandeau supérieur vous permet de confirmer et terminer votre propre directive, quel que soit l’onglet. La démo ne simule pas les réponses ultérieures des équipiers.

**Configurer** ouvre deux connexions indépendantes. La première connexion réelle désactive la démo. Le mode démo déconnecte le jeu et l’escouade.

### Mon état

Dans Star Citizen, ouvrez **Options › Comms, FOIP, VR & Head Tracking**. Réglez **Game Telemetry** sur **Yes**, laissez **Local Services Access** sur **Local Only** et copiez **Game Telemetry Passphrase**. Collez-la dans le champ du jeu puis cliquez sur **Connecter le jeu**. Entrez dans l’univers pour recevoir les mesures. Les actions de jeu peuvent rester désactivées.

Le client lit la dernière trame disponible sur le port local 2942 à une fréquence d’affichage de 10 Hz. Le tiret indique une valeur indisponible. Après trois secondes sans trame, les anciennes mesures sont masquées. **Toutes les mesures** affiche les champs disponibles du catalogue SDK avec leurs libellés techniques d’origine. Le schéma de vaisseau est décoratif. La version utilisée est [sc-5.0.4](https://github.com/cig-oss/starcitizen-sdk/tree/sc-5.0.4). Une mise à jour du jeu peut nécessiter un nouveau SDK. Voir le [guide du service](https://github.com/cig-oss/starcitizen-sdk/blob/main/docs/telemetry-service.md).

### Escouade et ordres

Dans **Configurer → Connexion**, gardez `wss://loicdelaunay.com/miracopilot/ws` ou indiquez votre propre serveur. Saisissez votre clé personnelle `mira_…` puis cliquez sur **Afficher mes espaces**. Choisissez un espace autorisé, même si vous n’en avez qu’un. Il n’y a plus de code d’invitation ni de mot de passe joueur.

Si les inscriptions sont ouvertes, utilisez **Inscription**, choisissez un pseudo et copiez immédiatement votre clé dans un gestionnaire de mots de passe. Toute personne disposant de cette clé peut accéder à votre compte. Si la clé est perdue, demandez son renouvellement à l’administrateur.

- **Hors ligne** coupe la connexion à l’escouade et le partage, tout en conservant la télémétrie locale du jeu et la clé en mémoire. Retournez dans **Configurer** pour choisir un autre espace.
- **Déconnexion** oublie le compte en mémoire. À la fermeture du client, la clé est également oubliée.
- **Quitter et actualiser la liste** quitte l’espace actif et récupère les nouvelles affectations. Si la liste est vide, demandez à l’administrateur de vous affecter à un espace.
- La présence et le statut choisi manuellement sont diffusés en temps réel. SOS et Besoin de renfort remontent en tête de liste. L’onglet Escouade affiche le nombre d’alliés concernés, en rouge si l’un d’eux a envoyé un SOS. Chaque pilote garde le contrôle de ses mesures.
- Le chef peut sélectionner un membre ou **Tous sauf moi**. Chaque destinataire connecté reçoit une directive de 160 caractères maximum. Toute l’escouade peut lire les directives et leur progression. Évitez les informations privées.
- Un seul ordre est conservé par joueur et par espace. Le chef peut le remplacer ou l’annuler avec la croix. Seul le destinataire peut le confirmer puis le terminer.
- Une reconnexion restaure la dernière directive. Le statut revient à En attente. Les messages émis pendant une coupure ne sont pas rejoués. Vérifiez le suivi avant de considérer une directive comme reçue.
- Limite de 64 joueurs simultanés par espace. Une connexion par compte et par espace. Après une coupure brutale, la présence précédente peut rester visible environ 30 secondes.

### Télémétrie de l’escouade

**Déploiement limité aux projets couverts par une autorisation spécifique de RSI.** La licence standard ne permet pas de regrouper la télémétrie de plusieurs joueurs. Vérifiez le bénéficiaire et la portée de la dérogation avant usage réel. Utilisez la démo pour tester sans envoyer de données.

1. Mettez à jour le serveur et les clients ensemble. Arrêtez l’ancien service et conservez sa base SQLite. Les anciennes versions ne gèrent pas ce message.
2. Connectez le jeu puis rejoignez votre espace. Chaque membre décide indépendamment de partager ou de garder ses mesures privées. Le chef ne peut pas activer le partage d’un autre joueur.
3. Dans **Escouade**, sélectionnez **Partager ma télémétrie**, lisez le détail puis **J’accepte de partager**. La démo fonctionne de la même façon avec des mesures fictives qui restent locales.
4. Cliquez sur **Arrêter le partage** ou sur **Stop** dans la barre du haut pour retirer immédiatement vos mesures. Une reconnexion au serveur, un changement d’espace ou une nouvelle connexion manuelle au jeu demandent une nouvelle confirmation. Une interruption momentanée du flux du jeu suspend les mesures. Elles reprennent si le SDK retrouve le jeu dans la même session de partage.

Sous chaque équipier, le serveur relaie uniquement la santé, l’oxygène, le pouls, la nutrition, l’hydratation, le nom du vaisseau, la vitesse en m/s, la coque, les boucliers et les deux réserves de carburant. Les jauges du pilote sont normalisées par rapport à leur maximum. Un tiret indique une valeur absente. Le rouge signale une réserve ou un niveau à 20 % ou moins. Les données sont visibles par l’hôte et tous les équipiers connectés à cet espace, y compris ceux qui arrivent pendant le partage. La liste ne contient ni position, ni solde, ni identité RSI, ni missions, ni phrase du jeu.

Le client limite les changements à cinq envois par seconde et renouvelle les mesures stables chaque seconde. Le serveur regroupe les mises à jour toutes les 200 ms. Il efface le dernier relevé à la déconnexion, à l’arrêt du partage ou après environ quatre secondes sans nouvel échantillon. En cas de perte du lien descendant, le client masque les anciennes mesures après cinq secondes sans nouvel état. Aucune mesure n’est écrite dans SQLite par MIRA. L’administrateur doit éviter de journaliser le contenu des trames et informer les utilisateurs de la portée de leur partage.

## Administrer le serveur

L’interface web est embarquée dans le binaire. Aucune base externe à installer. Utilisez toujours le même chemin de base SQLite.

### Windows

```powershell
.\mira-server.exe --db ./mira.db admin-key
.\mira-server.exe --db ./mira.db serve
```

### Linux x86-64

Utilisez un compte système dédié dans un répertoire privé accessible en écriture.

```sh
umask 077
tar xzf mira-server-linux-x64.tar.gz
./mira-server --db ./mira.db admin-key
./mira-server --db ./mira.db serve
```

### Première connexion et gestion

1. Ouvrez [la console locale](http://127.0.0.1:8787/admin) et entrez la clé `admin_…` produite par `admin-key`, votre adresse e-mail et un mot de passe de 12 à 256 caractères. Conservez ces identifiants. La clé initiale est consommée lors de la création du premier administrateur. Elle ne sert ensuite plus et ne peut pas être régénérée.
2. Aux démarrages suivants, lancez uniquement `serve`. Reconnectez-vous à la console par e-mail et mot de passe. La session expire après huit heures ou à la déconnexion.
3. Créez le compte joueur du chef, puis créez l’espace avec ce chef. Il en devient membre automatiquement. Le compte administrateur et le compte joueur sont distincts.
4. Créez chaque joueur avec son pseudo et un espace initial facultatif. Copiez sa clé unique et transmettez-la en privé. Cochez ou décochez ensuite les espaces sous son nom pour modifier ses droits. Transférez le commandement avant de retirer un chef.
5. Pour changer le mode d’inscription, choisissez **Administrateur uniquement** (par défaut) ou **Inscription ouverte** et cliquez sur **Enregistrer**. En mode ouvert, vous pouvez définir un espace d’accueil pour les futurs inscrits. Sans espace d’accueil, leurs comptes restent sans affectation jusqu’à votre intervention.

**Mise à niveau** — Sauvegardez la base et mettez à jour serveur et clients ensemble. Les comptes, espaces et ordres sont conservés. Une ancienne clé d’administration encore valide peut initialiser le premier administrateur. Les chefs récupèrent automatiquement leurs espaces. Les invitations précédentes ne prouvent pas une appartenance permanente. Affectez les autres joueurs manuellement et utilisez **Renouveler la clé** pour les anciens comptes qui utilisaient un e-mail. Les anciennes connexions par e-mail des joueurs ne sont plus acceptées.

### Domaine public

Le serveur écoute en clair sur la boucle locale. Ajoutez ce bloc dans le site HTTPS existant de `loicdelaunay.com` sous Caddy, en conservant ses autres routes.

```caddyfile
handle /miracopilot/* {
    reverse_proxy 127.0.0.1:8787
}
```

Vérifiez `https://loicdelaunay.com/miracopilot/health` puis ouvrez `https://loicdelaunay.com/miracopilot/admin`. Le proxy doit prendre en charge les WebSockets. Les routes fonctionnent également sans préfixe. Pour exposer directement le serveur en TLS, ajoutez à `serve` les arguments `--bind 0.0.0.0:8787 --cert /chemin/fullchain.pem --key /chemin/privkey.pem`.

Avant ouverture publique, limitez les connexions au niveau du proxy, limitez l’accès à la console aux administrateurs et prévoyez un canal de récupération de compte. Le mot de passe administrateur est haché avec Argon2id.

### Gestion et sauvegarde

| Commande après le nom du binaire | Effet |
|---|---|
| `list` | Lister les comptes, espaces et chefs sans afficher les secrets |
| `rotate-key Orion` | Remplacer la clé personnelle |
| `delete-room Horizon` | Supprimer l’espace et ses directives |
| `delete-account Orion` | Supprimer le compte et ses directives. Supprimer d’abord les espaces que ce joueur dirige |

Les droits sont revérifiés toutes les dix secondes. Les commandes de création peuvent être exécutées pendant le fonctionnement du serveur. Pour une sauvegarde simple, arrêtez le service et conservez ensemble `mira.db` et les éventuels fichiers SQLite associés. Protégez ces fichiers et les sauvegardes. Une seule instance serveur doit gérer une base donnée.

## Données et conditions

Les [sections 4 et 5 de la licence RSI](https://github.com/cig-oss/starcitizen-sdk/blob/main/LICENSE) encadrent l’usage du SDK. La télémétrie est privée par défaut. Le partage facultatif exige à la fois une dérogation RSI applicable et le consentement individuel des participants. Le protocole transporte également les statuts, les ordres et les réponses. Aucune action de jeu n’est déclenchée. Le SDK est utilisé sans modification. Les graphismes MIRA sont originaux. Conservez les notices avec chaque copie.

Le client conserve uniquement l’adresse du serveur et les préférences de démo et de mise à jour dans `%LOCALAPPDATA%\MiraCopilot\data\client.db`. Fermez le client puis supprimez cette base pour réinitialiser les préférences. Les secrets ne sont pas enregistrés par MIRA. Si vous avez copié une phrase ou une clé, pensez à votre historique de presse-papiers.

La base serveur conserve l’e-mail et le hachage du mot de passe administrateur, les éventuels anciens identifiants hachés et e-mails, les affectations, les noms des comptes et des espaces, les empreintes des secrets aléatoires de 256 bits et le dernier ordre de chaque joueur jusqu’à remplacement, annulation ou suppression. La présence et les statuts sont temporaires. Pour le support ou la suppression des données, contactez l’administrateur du serveur. Avant de distribuer le client, communiquez aux joueurs ses coordonnées de support et de confidentialité ainsi que vos règles de conservation des sauvegardes.

## Versions et mises à jour

À chaque démarrage, même en mode démo, le client Windows consulte les [Releases GitHub](https://github.com/loicdelaunay/MIRACopilot/releases) sauf si cette option est désactivée dans **Configurer**. La vérification manuelle reste disponible. Le client vérifie la signature Ed25519 du manifeste, la version stable et le SHA-256 du ZIP. Il remplace uniquement l’exécutable dans un dossier accessible en écriture. Redémarrez à votre convenance. Pour le serveur, sauvegardez la base, arrêtez le service et remplacez le binaire manuellement.

La CI teste et compile sur Windows et Linux à chaque push sur `main` ou `release`. Seul un push sur `release` publie après succès les trois archives, leurs empreintes et le manifeste signé sous le tag `v0.1.<numéro d’exécution>`. La clé privée est le secret `MIRA_UPDATE_KEY` de l’environnement GitHub `release`. Conservez la clé publique embarquée pour maintenir la compatibilité des installations.

## Recompiler et tester

Les sources sont organisées en trois crates Cargo. Rust 1.100.1 est fixé dans `rust-toolchain.toml`. Pour compiler le client, installez aussi les outils C++ MSVC, le SDK Windows et `protoc` sur le PATH ou configurez `PROTOC`. Les exécutables distribués n’ont pas besoin de Rust, de Python ou de protoc.

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --locked --profile desktop -p mira-client --target x86_64-pc-windows-msvc --target-dir target/windows
cargo build --locked --release -p mira-server --target x86_64-pc-windows-msvc --target-dir target/windows
python mcp/check.py
```

Sur Linux avec le compilateur C musl et la cible Rust correspondante, utilisez `cargo build --locked --release -p mira-server --target x86_64-unknown-linux-musl --target-dir target/linux`. Le script `python scripts/package.py` produit les trois archives à partir de ces sorties.

### Tests MCP hors écran

Le serveur de test `python mcp/server.py` utilise le transport stdio de MCP. Sa configuration Codex est dans `.codex/config.toml`. Le lancer depuis la racine du projet. Python 3.10+ suffit avec les prérequis Cargo ci-dessus. Il ne lance pas l’application de bureau et ne prend pas le contrôle du clavier ou de la souris. Chaque outil exécute une sélection fixe de tests Rust. Le premier appel peut compiler les dépendances.

| Outil | Périmètre |
|---|---|
| `mira_ui` | Fenêtre GPUI hors écran, clics simulés, état résultant et données fictives. Aucun accès aux préférences utilisateur |
| `mira_telemetry` | SDK officiel simulé, vérification des champs envoyés en WebSocket et arrêt de la diffusion |
| `mira_squad` | SQLite en mémoire, authentification, TLS, isolation, statuts et cycle de vie des ordres |

Exemple d’arguments pour `mira_ui` avec une séquence personnalisée.

```json
{"steps":["squad","share","confirm","stop","support","orders","orion","regroup","send","ack","finish","me"]}
```

Les tests d’interface inspectent les composants et les effets des clics. Ils ne mesurent ni le rendu du pilote graphique ni les performances du jeu.
