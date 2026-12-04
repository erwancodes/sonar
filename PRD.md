# PRD : Sonar

> Logiciel Windows de découverte d'appareils Digi International sur un réseau local.
> Stack : Tauri 2, Rust, React + TypeScript.

## 1. Contexte

Trouver un appareil Digi (Connect, PortServer, routeur Digi...) sur un réseau est souvent galère : l'IP peut être inconnue, mal configurée ou hors du sous-réseau. L'outil officiel "Digi Device Discovery" existe mais il est vieillot et limité.

Sonar est une app Windows légère, moderne et rapide qui détecte les appareils Digi en une seconde, et qui permet aussi de scanner un sous-réseau par préfixe d'IP.

## 2. Objectifs

- Découvrir tous les appareils Digi présents sur le réseau local en moins de 2 secondes.
- Afficher pour chaque appareil : IP, masque, passerelle, MAC, modèle, firmware, DHCP on/off.
- Permettre de scanner un préfixe d'IP (ex. `192.168.1`) en moins de 5 secondes.
- Ouvrir l'interface web d'un appareil en un clic.
- Exporter les résultats en CSV.

### Non-objectifs (V1)

- Modifier la configuration réseau d'un appareil (IP, DHCP) via ADDP.
- Mettre à jour le firmware.
- Support macOS / Linux (Tauri le permet, mais pas prioritaire).
- Scan de ports avancé type nmap.

## 3. Utilisateurs cibles

- Techniciens réseau et industriels qui installent ou dépannent du matériel Digi.
- Étudiants BTS SIO / admins en stage qui doivent inventorier un réseau.
- Moi, pour apprendre Rust, Tauri et les protocoles réseau.

## 4. Fonctionnalités

### F1 : Découverte Digi (ADDP) [V1, prioritaire]

- Bouton "Découvrir les Digi".
- Envoi d'une requête ADDP en UDP multicast sur `224.0.5.128:2362`, sur chaque interface réseau active.
- Écoute des réponses pendant 2 s (configurable).
- Parsing des champs ADDP : IP, masque, passerelle, MAC, nom du modèle, firmware, DHCP, nom d'hôte.
- Affichage en live dans un tableau dès qu'une réponse arrive.
- Dédoublonnage par adresse MAC.

### F2 : Scan par préfixe d'IP [V2]

- Champ de saisie du préfixe (ex. `192.168.1`), pré-rempli avec le sous-réseau de l'interface active.
- Scan parallèle de `.1` à `.254` (tokio) : ping ICMP + tentative TCP sur 80, 443, 22, 23.
- Lecture de la table ARP Windows (`GetIpNetTable2`) pour récupérer les MAC.
- Badge "Digi" si la MAC commence par `00:40:9D`.
- Barre de progression et résultats en live.

### F3 : Actions sur un appareil [V1]

- Ouvrir `http://<ip>` dans le navigateur par défaut.
- Copier l'IP ou la MAC.
- Détail de l'appareil dans un panneau latéral.

### F4 : Export [V1]

- Export CSV de la liste affichée.

### F5 : Paramètres [V2]

- Choix de l'interface réseau.
- Timeout ADDP et timeout du scan.
- Thème clair / sombre.

## 5. Parcours utilisateur

1. J'ouvre Sonar.
2. Je clique sur "Découvrir les Digi".
3. Les appareils apparaissent en live dans le tableau.
4. Je clique sur une ligne pour voir le détail, ou sur "Ouvrir" pour accéder à l'interface web.
5. J'exporte la liste en CSV si besoin.

Si rien ne répond (multicast bloqué), un message propose de passer en mode "Scan réseau" (F2).

## 6. Architecture technique

### Frontend (React + TS + Vite)

- Vue principale : onglets "Digi" et "Scan réseau".
- Tableau des appareils (tri, filtre texte).
- Écoute des events Tauri : `device-found`, `scan-progress`, `scan-done`.

### Backend (Rust)

| Module | Rôle | Crates |
|---|---|---|
| `addp.rs` | Construction du paquet ADDP, envoi multicast, parsing des réponses | `socket2`, `tokio` |
| `scanner.rs` | Scan du préfixe IP en parallèle | `tokio`, `surge-ping` |
| `arp.rs` | Lecture de la table ARP Windows | `windows` |
| `interfaces.rs` | Liste des interfaces réseau actives | `if-addrs` |
| `export.rs` | Génération du CSV | `csv`, `serde` |

### Commandes Tauri

- `list_interfaces() -> Vec<Interface>`
- `discover_digi(timeout_ms: u64)` : émet `device-found` puis `scan-done`
- `scan_subnet(prefix: String)` : émet `device-found`, `scan-progress`, `scan-done`
- `export_csv(devices: Vec<Device>, path: String)`

### Modèle de données

```ts
type Device = {
  ip: string
  mac: string | null
  isDigi: boolean
  model?: string
  firmware?: string
  netmask?: string
  gateway?: string
  dhcp?: boolean
  hostname?: string
  source: "addp" | "scan"
}
```

## 7. Contraintes et exigences non fonctionnelles

- Binaire Windows < 15 Mo (Tauri + WebView2).
- Aucune donnée envoyée sur Internet, aucun tracking.
- Pas de droits admin requis pour l'ADDP. Le ping ICMP peut en demander : fallback TCP si non dispo.
- Pare-feu Windows : prévoir un message clair si l'UDP 2362 est bloqué.
- Usage uniquement sur des réseaux dont on a l'autorisation (mention dans l'écran "À propos").

## 8. Roadmap

| Version | Contenu |
|---|---|
| V1 | ADDP, tableau live, ouvrir interface web, copier IP/MAC, export CSV |
| V2 | Scan par préfixe, détection MAC Digi, paramètres, choix d'interface |
| V3 | Modification IP / DHCP via ADDP, reboot à distance, installeur signé |

## 9. Critères de succès

- Un appareil Digi branché sur le réseau est détecté en moins de 2 s dans 95 % des cas.
- Scan d'un /24 complet en moins de 5 s.
- L'app démarre en moins de 1 s.

## 10. Risques

- Spécification ADDP peu documentée publiquement : s'appuyer sur des implémentations open source existantes et tester sur un vrai appareil.
- Multicast filtré par certains switchs / VLAN : d'où le fallback F2.
- Nom "Digi" déposé : ne pas l'utiliser dans le nom ni le logo de l'app.
