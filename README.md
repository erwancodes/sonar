<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="Icône de Sonar : des anneaux blancs sur un carré vert">
</p>

<h1 align="center">Sonar</h1>

<p align="center">
  <strong>Tous vos appareils Digi en deux secondes. Un /24 entier en cinq.</strong><br>
  Petit utilitaire Windows, natif, sans installation obligatoire et sans connexion Internet.
</p>

<p align="center">
  <a href="https://github.com/erwancodes/sonar/releases/latest"><img alt="Télécharger" src="https://img.shields.io/github/v/release/erwancodes/sonar?label=t%C3%A9l%C3%A9charger&color=5c6b54"></a>
  <img alt="Windows 10 et 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0b0c0e">
  <img alt="Licence MIT" src="https://img.shields.io/badge/licence-MIT-5d6470">
</p>

![Sonar, onglet Appareils Digi avec le panneau de détail ouvert](docs/panel.png)

> Les captures sont faites en mode démo : les appareils, adresses et MAC affichés sont fictifs.

## Pourquoi

Sur un site industriel, un Digi Connect ME ou un PortServer dort souvent dans une armoire avec une IP fixe que plus personne ne connaît. Il ne répond pas au ping depuis votre sous-réseau, et l'outil officiel de découverte est lourd à installer.

Sonar fait une chose : il envoie la requête **ADDP** (Advanced Device Discovery Protocol) sur chaque carte réseau, en multicast et en broadcast, et liste ce qui répond. Les Digi répondent même quand leur IP n'est pas dans votre plage : Sonar les marque « Hors plage » et explique pourquoi le navigateur ne peut pas encore les ouvrir. C'est fait pour retrouver un Digi dont on ne connaît pas l'adresse.

## Ce qu'il sait faire

| | |
|---|---|
| **Découverte Digi (ADDP)** | Multicast vers `224.0.5.128:2362` sur toutes les interfaces actives, réponses en direct, dédoublonnage par MAC. IP, MAC, modèle, firmware, masque, passerelle, DNS, DHCP et nom d'hôte. Écoute de 2 s, réglable. |
| **Scan de sous-réseau** | Les 254 adresses d'un /24 testées en parallèle : ping ICMP, ports TCP 80, 443, 22 et 23, puis la table ARP de Windows pour les MAC. Les MAC Digi (OUI `00:40:9D`) sont signalées. Barre de progression, annulation à tout moment. |
| **Actions** | Ouvrir l'interface web de l'appareil (`http://ip`), copier l'IP ou la MAC, panneau de détail complet. |
| **Export CSV** | Séparateur `;` et BOM UTF-8, s'ouvre tel quel dans Excel en français. |
| **Réglages** | Interface réseau, délais, thème clair, sombre ou système. |
| **Hors ligne** | Aucune télémétrie, aucun compte, aucune requête vers Internet. Les polices sont embarquées. |

<table>
  <tr>
    <td><img src="docs/hero.png" alt="Écran d'accueil de Sonar avant la première découverte"></td>
    <td><img src="docs/scan.png" alt="Scan d'un sous-réseau 192.168.1 avec 12 hôtes actifs"></td>
  </tr>
  <tr>
    <td align="center">Accueil : un clic sur Découvrir les Digi</td>
    <td align="center">Scan réseau : ping, ports et ARP</td>
  </tr>
  <tr>
    <td><img src="docs/digi.png" alt="Inventaire de quatre appareils Digi avec leurs indicateurs"></td>
    <td><img src="docs/dark.png" alt="Thème sombre avec le panneau de détail"></td>
  </tr>
  <tr>
    <td align="center">Quatre Digi trouvés en 2 s</td>
    <td align="center">Thème sombre</td>
  </tr>
</table>

## Installer

Téléchargez la dernière version dans les [Releases](https://github.com/erwancodes/sonar/releases/latest) :

- **`Sonar_x.y.z_x64-setup.exe`** : installeur, sans droits administrateur (installation dans le profil utilisateur).
- **`Sonar-portable.exe`** : un seul fichier, à lancer depuis une clé USB.

Windows 10 ou 11, 64 bits. WebView2 est déjà présent sur ces systèmes ; l'installeur le récupère s'il manque.

> **Pare-feu.** Au premier lancement, Windows demande d'autoriser Sonar. Acceptez, en cochant aussi les réseaux publics si votre Wi-Fi est classé public : sinon les réponses ADDP (UDP 2362) sont bloquées et la découverte ne trouve rien. Si vous avez fermé la fenêtre, Windows a créé une règle de blocage : supprimez-la dans « Pare-feu Windows Defender > Autoriser une application ».
>
> **SmartScreen.** Le binaire n'est pas signé : cliquez sur *Informations complémentaires* puis *Exécuter quand même*.

## Utiliser

1. **Appareils Digi** : cliquez sur *Découvrir les Digi*. Les appareils apparaissent au fil des réponses.
2. **Scan réseau** : vérifiez le préfixe (pré-rempli avec celui de votre carte, par exemple `192.168.1`), puis lancez le scan.
3. Cliquez sur une ligne pour le détail. `Ctrl+F` filtre la liste, *Exporter en CSV* enregistre la liste.

Aucun Digi ne répond ? Vérifiez le pare-feu, puis branchez le PC **en câble** sur le même switch que le Digi : en Wi-Fi, beaucoup de box ne relaient pas la requête ADDP vers leurs ports Ethernet, et certains switchs managés filtrent le multicast. Le scan réseau reste une solution de repli : il repère par leur MAC les Digi de votre plage.

## Usage autorisé uniquement

N'utilisez Sonar que sur des réseaux que vous administrez ou pour lesquels vous avez une autorisation explicite. Un scan de ports, même léger, peut être détecté et considéré comme intrusif.

## Sous le capot

- **[Tauri 2](https://tauri.app)** et **Rust** pour le cœur réseau, **React 19** et **TypeScript** pour l'interface. Exécutable d'environ 4 Mo.
- ADDP implémenté à la main (en-tête `DIGI`, champs TLV), avec `socket2` pour choisir l'interface de sortie du multicast.
- ICMP et ARP via `iphlpapi` (`IcmpSendEcho`, `SendARP`, `GetIpNetTable2`) : **aucun droit administrateur** nécessaire, contrairement aux sockets brutes.
- Scan en 254 tâches `tokio` concurrentes, chacune limitée par le délai réglé.

```
src-tauri/src/
  addp.rs        protocole ADDP : requête, parsing, découverte multi-interface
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
npm test             # tests Rust (protocole ADDP, scan, CSV)
npm run app:build    # .exe et installeur dans src-tauri/target/release
```

Pas de Digi sous la main ? `npm run fake-digi` lance un faux répondeur ADDP qui annonce trois appareils fictifs sur le réseau local.

## Licence

[MIT](LICENSE). Digi, Digi Connect et PortServer sont des marques de Digi International Inc. Sonar est un projet indépendant, ni affilié ni approuvé par Digi International.
