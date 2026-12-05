<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="Icône de Sonar : des anneaux blancs sur un carré vert">
</p>

<h1 align="center">Sonar</h1>

<p align="center">
  <strong>Vos Digi et vos Moxa en deux secondes, même ceux d'une autre plage IP.</strong><br>
  Petit utilitaire Windows, natif, sans installation obligatoire, qui se met à jour en un clic.
</p>

<p align="center">
  <a href="https://github.com/erwancodes/sonar/releases/latest"><img alt="Télécharger" src="https://img.shields.io/github/v/release/erwancodes/sonar?label=t%C3%A9l%C3%A9charger&color=5c6b54"></a>
  <img alt="Windows 10 et 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0b0c0e">
  <img alt="Licence MIT" src="https://img.shields.io/badge/licence-MIT-5d6470">
</p>

![Sonar, onglet Digi et Moxa avec le panneau de détail ouvert](docs/panel.png)

> Les captures sont faites en mode démo : les appareils, adresses et MAC affichés sont fictifs.

## Pourquoi

Sur un site industriel, un Digi Connect ME, un PortServer ou un Moxa NPort dort souvent dans une armoire avec une IP fixe que plus personne ne connaît. Souvent cette IP n'est même pas dans la plage de votre PC : il ne répond pas au ping, et les outils officiels de découverte sont lourds à installer.

Sonar fait une chose : retrouver ces appareils sans connaître leur adresse.

1. Il envoie la requête **ADDP** (Digi) et la requête de recherche **Moxa** (UDP 4800) sur chaque carte réseau, en multicast et en broadcast, et liste ce qui répond.
2. Si un appareil ne répond pas à ces protocoles, la **recherche hors plage** envoie une requête ARP brute à chaque adresse de tout l'espace privé (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`) et du lien local (`169.254.0.0/16`). Tout appareil branché sur le même réseau physique répond à l'ARP, **quelle que soit son IP** : Sonar le reconnaît à sa MAC.

Un appareil trouvé hors de votre plage est marqué « Hors plage », et Sonar vous donne la commande qui ajoute à votre carte une IP dans sa plage pour pouvoir l'ouvrir.

## Ce qu'il sait faire

| | |
|---|---|
| **Découverte Digi (ADDP)** | Multicast vers `224.0.5.128:2362` sur toutes les interfaces actives, réponses en direct, dédoublonnage par MAC. IP, MAC, modèle, firmware, masque, passerelle, DNS, DHCP et nom d'hôte. Écoute de 2 s, réglable. |
| **Découverte Moxa** | Requête de recherche de l'utilitaire NPort sur UDP 4800, en broadcast, en même temps que l'ADDP. Lecture seule : aucune commande de configuration n'est envoyée. |
| **Recherche hors plage** | Balayage ARP via Npcap de toutes les IP privées par défaut, `10.x.x.x` compris (18 millions d'adresses). Les fins d'adresse que l'on donne à la main (`.1`, `.254`, `.100`, `.10`…) passent en premier dans chaque /24 : un appareil configuré à la main sort en général dans les premières minutes. 3 000 requêtes par seconde par défaut (tout le privé en 1 h 40), jusqu'à 20 000 en câble (15 min). Trouve les Digi et les Moxa par leur MAC (`00:40:9D`, `00:90:E8`, `50:0B:88`). Préréglages : tout le privé, plages courantes (un /16 de chaque, 90 s), IP d'usine Moxa (`192.168.127.254`), lien local. |
| **Scan de sous-réseau** | Les 254 adresses d'un /24 testées en parallèle : ping ICMP, ports TCP 80, 443, 22 et 23, puis la table ARP de Windows pour les MAC. Les MAC Digi et Moxa sont signalées. Barre de progression, annulation à tout moment. |
| **Actions** | Ouvrir l'interface web de l'appareil (`http://ip`), copier l'IP ou la MAC, panneau de détail complet. Pour un appareil hors plage : la commande `netsh` qui ajoute une IP dans sa plage, et celle qui l'enlève. |
| **Export CSV** | Séparateur `;` et BOM UTF-8, s'ouvre tel quel dans Excel en français. |
| **Réglages** | Interface réseau, délais, thème clair, sombre ou système. |
| **Mise à jour** | Au lancement, Sonar lit le numéro de la dernière version sur GitHub. Si une version plus récente existe, un clic la télécharge, vérifie sa signature et l'installe sans rien désinstaller : Sonar se ferme et se relance tout seul, réglages gardés. Vérification désactivable dans les paramètres. L'exe portable renvoie vers la page de téléchargement. |
| **Hors ligne** | Aucune télémétrie, aucun compte. La seule requête vers Internet est la lecture du numéro de version (désactivable). Les polices sont embarquées. |

<table>
  <tr>
    <td><img src="docs/hero.png" alt="Écran d'accueil de Sonar avant la première découverte"></td>
    <td><img src="docs/scan.png" alt="Scan d'un sous-réseau 192.168.1 avec 12 hôtes actifs"></td>
  </tr>
  <tr>
    <td align="center">Accueil : un clic sur Découvrir Digi et Moxa</td>
    <td align="center">Scan réseau : ping, ports et ARP</td>
  </tr>
  <tr>
    <td><img src="docs/digi.png" alt="Inventaire de quatre Digi et deux Moxa avec leurs indicateurs"></td>
    <td><img src="docs/dark.png" alt="Thème sombre avec le panneau de détail"></td>
  </tr>
  <tr>
    <td align="center">Digi et Moxa trouvés en 2 s</td>
    <td align="center">Thème sombre</td>
  </tr>
  <tr>
    <td colspan="2"><img src="docs/deep.png" alt="Recherche hors plage : balayage ARP de quatre plages privées, Digi et Moxa trouvés dans d'autres plages"></td>
  </tr>
  <tr>
    <td colspan="2" align="center">Hors plage : balayage ARP de 262 144 adresses, les Digi et Moxa d'autres plages apparaissent</td>
  </tr>
</table>

## Installer

Téléchargez la dernière version dans les [Releases](https://github.com/erwancodes/sonar/releases/latest) :

- **`Sonar_x.y.z_x64-setup.exe`** : installeur, sans droits administrateur (installation dans le profil utilisateur).
- **`Sonar-portable.exe`** : un seul fichier, à lancer depuis une clé USB.

Avec l'installeur, les versions suivantes s'installent depuis Sonar en un clic (à partir de la 0.3.0 : une 0.2.x doit être remplacée une fois à la main).

Windows 10 ou 11, 64 bits. WebView2 est déjà présent sur ces systèmes ; l'installeur le récupère s'il manque.

**Npcap** (gratuit, [npcap.com](https://npcap.com/#download)) n'est nécessaire que pour la recherche hors plage : c'est lui qui permet d'envoyer des requêtes ARP brutes. Tout le reste fonctionne sans. Sonar le détecte au lancement et propose le lien s'il manque.

> **Pare-feu.** Au premier lancement, Windows demande d'autoriser Sonar. Acceptez, en cochant aussi les réseaux publics si votre Wi-Fi est classé public : sinon les réponses ADDP (UDP 2362) et Moxa (UDP 4800) sont bloquées et la découverte ne trouve rien. Si vous avez fermé la fenêtre, Windows a créé une règle de blocage : supprimez-la dans « Pare-feu Windows Defender > Autoriser une application ».
>
> **SmartScreen.** Le binaire n'est pas signé : cliquez sur *Informations complémentaires* puis *Exécuter quand même*.

## Utiliser

1. **Digi et Moxa** : cliquez sur *Découvrir Digi et Moxa*. Les appareils apparaissent au fil des réponses.
2. **Hors plage** : un appareil manque ? Gardez les plages proposées (ou choisissez un préréglage), puis *Chercher*. Sonar affiche le nombre d'adresses et la durée estimée.
3. **Scan réseau** : vérifiez le préfixe (pré-rempli avec celui de votre carte, par exemple `192.168.1`), puis lancez le scan.
4. Cliquez sur une ligne pour le détail. `Ctrl+F` filtre la liste, *Exporter en CSV* enregistre la liste.

### Ouvrir un appareil d'une autre plage

Un Moxa d'usine en `192.168.127.254` ne peut pas être ouvert depuis un PC en `192.168.1.x`. Le panneau de détail propose une commande qui ajoute à votre carte une seconde IP dans la plage de l'appareil, par exemple :

```powershell
netsh interface ipv4 add address "Ethernet" 192.168.127.10 255.255.255.0
```

Lancez-la dans un terminal **administrateur**, ouvrez l'appareil, puis retirez l'IP avec la commande *Copier pour annuler*. Sonar ne modifie jamais lui-même votre configuration réseau.

Rien ne répond ? Vérifiez le pare-feu, puis branchez le PC **en câble** sur le même switch que l'appareil : en Wi-Fi, beaucoup de box ne relaient pas les requêtes de découverte vers leurs ports Ethernet, et certains switchs managés filtrent le multicast. La recherche hors plage, elle, passe partout où l'ARP passe : même réseau physique, même VLAN.

## Usage autorisé uniquement

N'utilisez Sonar que sur des réseaux que vous administrez ou pour lesquels vous avez une autorisation explicite. Un scan de ports ou un balayage ARP, même léger, peut être détecté et considéré comme intrusif.

## Sous le capot

- **[Tauri 2](https://tauri.app)** et **Rust** pour le cœur réseau, **React 19** et **TypeScript** pour l'interface. Exécutable d'environ 4 Mo.
- ADDP implémenté à la main (en-tête `DIGI`, champs TLV), avec `socket2` pour choisir l'interface de sortie du multicast.
- Recherche Moxa : requête de 8 octets sur UDP 4800, MAC lue dans la réponse, IP lue dans l'adresse source.
- Balayage ARP : trames Ethernet construites à la main et envoyées par `wpcap.dll` (Npcap), chargée à l'exécution. Sans Npcap, l'application démarre normalement.
- ICMP et ARP via `iphlpapi` (`IcmpSendEcho`, `SendARP`, `GetIpNetTable2`) : **aucun droit administrateur** nécessaire, contrairement aux sockets brutes.
- Scan en 254 tâches `tokio` concurrentes, chacune limitée par le délai réglé.

```
src-tauri/src/
  addp.rs        protocole ADDP : requête, parsing, découverte multi-interface
  moxa.rs        recherche Moxa sur UDP 4800
  arpsweep.rs    balayage ARP hors plage via Npcap
  scanner.rs     scan /24 : ICMP, TCP, ARP
  arp.rs         appels iphlpapi (Windows)
  interfaces.rs  cartes réseau actives
  export.rs      CSV
  lib.rs         commandes et événements Tauri
src/             interface React
```

## Développer

Prérequis : Node 22+, Rust stable, et les [prérequis Tauri pour Windows](https://tauri.app/start/prerequisites/).

```powershell
npm install
npm run app:dev      # application avec rechargement à chaud
npm run dev          # interface seule dans le navigateur, en mode démo
npm test             # tests Rust (ADDP, Moxa, ARP, scan, CSV)
npm run app:build    # .exe et installeur dans src-tauri/target/release
```

Pas de Digi sous la main ? `npm run fake-digi` lance un faux répondeur ADDP qui annonce trois appareils fictifs sur le réseau local.

Diagnostic du balayage en console (Npcap requis) :

```powershell
cargo run --release --manifest-path src-tauri/Cargo.toml --example sweep -- 192.168.1.0/24 192.168.127.0/24
```

## Licence

[MIT](LICENSE). Digi, Digi Connect et PortServer sont des marques de Digi International Inc. Moxa et NPort sont des marques de Moxa Inc. Sonar est un projet indépendant, ni affilié ni approuvé par ces sociétés. Npcap est distribué séparément par Insecure.Com LLC sous sa propre licence.
