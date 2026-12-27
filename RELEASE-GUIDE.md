# RayEtch Build Guide

[English](#english) · [Italiano](#italiano) · [Español](#español) · [Français](#français) · [Deutsch](#deutsch)

---

## English

This guide explains how to compile RayEtch on macOS, Windows, and Linux. Build on the target operating system whenever possible; cross-compiling can require additional tools and is not covered here.

### Before you start

Install Rust and the native tools required by your operating system, as described below.

### Install Rust and build prerequisites

Install the stable Rust toolchain with rustup on each build computer. Rustup installs `rustc`, Cargo, and the `rustup` command.

#### macOS

1. Install Apple's Xcode Command Line Tools:

   ```sh
   xcode-select --install
   ```

2. Install Rust from Terminal:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   When the menu appears, press **1**, then **Enter**. When it finishes, run:

   ```sh
   source "$HOME/.cargo/env"
   ```

3. Close and reopen Terminal, then check `rustc --version` and `cargo --version`. Xcode Command Line Tools provide the Apple compiler, SDK, `lipo`, `sips`, `iconutil`, and signing utilities used to make the app bundle.

#### Windows

1. Install the **Visual Studio Build Tools** from <https://visualstudio.microsoft.com/downloads/>. In the installer, select **Desktop development with C++**, including the MSVC toolchain and a Windows SDK.
2. Download and run `rustup-init.exe` from <https://rustup.rs>. Keep the default stable **MSVC** toolchain (`x86_64-pc-windows-msvc` on 64-bit Windows).
3. Open a new PowerShell window and check `rustc --version` and `cargo --version`. If the linker or resource compiler is not found, reopen the Build Tools installer and verify the C++ workload and Windows SDK are installed.

#### Linux

Install the native development packages first. On Ubuntu/Debian:

```sh
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev libwebkit2gtk-4.1-dev libclang-dev nasm
```

On Fedora:

```sh
sudo dnf install gcc pkgconf systemd-devel gtk3-devel webkit2gtk4.1-devel clang-devel nasm
```

Install Rust from a terminal:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

When the menu appears, press **1**, then **Enter**. When it finishes, run:

```sh
source "$HOME/.cargo/env"
```

Open a new terminal and check `rustc --version` and `cargo --version`. The listed native packages provide the C toolchain, GTK3, udev/systemd headers, and `pkg-config` required by dependencies.

### Build RayEtch

Run commands from the project root, the directory containing `Cargo.toml`.

#### macOS

Create the app for this Mac:

```sh
sh scripts/macos-app.sh
```

To build for a specific architecture:

```sh
sh scripts/macos-app.sh arm
sh scripts/macos-app.sh intel
sh scripts/macos-app.sh universal
```

The app is created at `dist/RayEtch.app`. The script installs missing Rust targets with rustup and signs the app locally. Universal includes both Apple Silicon and Intel; it requires Xcode Command Line Tools. The resulting app is not notarized by Apple.

#### Windows

On a Windows PC, open PowerShell in the project root and run:

```powershell
cargo build --release
```

The executable is created at `target\release\rayetch.exe`. If compilation appears idle, check Task Manager; Rust may still be compiling a dependency. On a computer with limited memory, reduce parallel build jobs:

```powershell
$env:CARGO_BUILD_JOBS = "2"
cargo build --release
```

The native MSVC C++ build tools and resource compiler must be available to Rust.

#### Linux

On the Linux computer, after installing the native packages listed above, run one of these commands from the project root:

To build only the executable:

```sh
cargo build --release
```

It is created at `target/release/rayetch`.

For a full installation for the current user (no `sudo`), including an application-menu entry:

```sh
sh scripts/install-linux.sh
```

The script runs `cargo build --release` and installs the executable in `~/.local/bin`, the icons and `.rayetch` file association in the user's data directories, and a launcher in the applications menu. If `rayetch` cannot be found in a terminal, add `~/.local/bin` to your `PATH`. The destination computer must also provide the required system libraries.

To create a Linux distribution archive on the Linux build computer:

```sh
sh scripts/package-linux-installer.sh
```

The `.tar.gz` archive is created in `release-archives/`. On the target computer, extract it and run `sh install.sh` from the extracted folder to install RayEtch for the current user without `sudo`. Run `sh uninstall.sh` from that folder to remove it. Build and target computers must use the same supported architecture, and the target must provide the required system libraries.

On Debian/Ubuntu, Fedora, Arch Linux and openSUSE, run `sh install-with-dependencies.sh` instead to install the common runtime packages with `sudo` before installing RayEtch for the current user. The script asks for confirmation and requires configured package repositories and network access. System packages remain installed after `sh uninstall.sh`. It checks linked libraries but cannot guarantee graphics drivers, desktop portal functionality or binary compatibility across all Linux versions.

### Verify the build

Confirm that the build finishes without errors, then launch the app or executable on the target operating system. If possible, test it on another computer as well. macOS builds are signed locally, not notarized by Apple, so macOS may ask you to authorize the app before opening it.

---

## Italiano

Questa guida spiega come compilare RayEtch su macOS, Windows e Linux. Quando possibile, compila sul sistema operativo di destinazione: la compilazione incrociata può richiedere strumenti aggiuntivi e non è trattata qui.

### Prima di iniziare

Installa Rust e gli strumenti nativi richiesti dal sistema operativo, come descritto sotto.

### Installare Rust e i prerequisiti di compilazione

Installa la toolchain stabile di Rust con rustup su ogni computer di compilazione. Rustup installa `rustc`, Cargo e il comando `rustup`.

#### macOS

1. Installa gli Xcode Command Line Tools di Apple:

   ```sh
   xcode-select --install
   ```

2. Installa Rust dal Terminale:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Quando compare il menu, premi **1** e poi **Invio**. Al termine esegui:

   ```sh
   source "$HOME/.cargo/env"
   ```

3. Chiudi e riapri il Terminale, poi verifica con `rustc --version` e `cargo --version`. Gli Xcode Command Line Tools forniscono il compilatore Apple, l'SDK, `lipo`, `sips`, `iconutil` e gli strumenti di firma usati per creare il bundle dell'app.

#### Windows

1. Installa i **Visual Studio Build Tools** da <https://visualstudio.microsoft.com/downloads/>. Nel programma di installazione seleziona **Sviluppo desktop con C++**, includendo la toolchain MSVC e un Windows SDK.
2. Scarica ed esegui `rustup-init.exe` da <https://rustup.rs>. Mantieni la toolchain stabile **MSVC** predefinita (`x86_64-pc-windows-msvc` su Windows a 64 bit).
3. Apri una nuova finestra di PowerShell e verifica con `rustc --version` e `cargo --version`. Se non vengono trovati il linker o il compilatore di risorse, controlla nel programma di installazione dei Build Tools che siano presenti il carico di lavoro C++ e il Windows SDK.

#### Linux

Installa prima i pacchetti di sviluppo nativi. Su Ubuntu/Debian:

```sh
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev libwebkit2gtk-4.1-dev libclang-dev nasm
```

Su Fedora:

```sh
sudo dnf install gcc pkgconf systemd-devel gtk3-devel webkit2gtk4.1-devel clang-devel nasm
```

Installa Rust dal terminale:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Quando compare il menu, premi **1** e poi **Invio**. Al termine esegui:

```sh
source "$HOME/.cargo/env"
```

Apri un nuovo terminale e verifica con `rustc --version` e `cargo --version`. I pacchetti nativi elencati forniscono la toolchain C, GTK3, gli header udev/systemd e `pkg-config` richiesti dalle dipendenze.

### Compilare RayEtch

Esegui i comandi dalla cartella principale del progetto, dove si trova `Cargo.toml`.

#### macOS

Per creare l'app per questo Mac:

```sh
sh scripts/macos-app.sh
```

Per compilare per un'architettura specifica:

```sh
sh scripts/macos-app.sh arm
sh scripts/macos-app.sh intel
sh scripts/macos-app.sh universal
```

L'app viene creata in `dist/RayEtch.app`. Lo script installa con rustup gli eventuali target Rust mancanti e firma l'app localmente. Universal include Apple Silicon e Intel e richiede gli Xcode Command Line Tools. L'app risultante non è autenticata da Apple.

#### Windows

Su un PC Windows, apri PowerShell nella cartella principale del progetto ed esegui:

```powershell
cargo build --release
```

L'eseguibile viene creato in `target\release\rayetch.exe`. Se sembra ferma, controlla Gestione attività: Rust potrebbe essere ancora impegnato a compilare una dipendenza. Su un computer con poca memoria puoi limitare i processi di compilazione:

```powershell
$env:CARGO_BUILD_JOBS = "2"
cargo build --release
```

Gli strumenti di compilazione C++ nativi MSVC e il compilatore di risorse devono essere disponibili a Rust.

#### Linux

Sul computer Linux, dopo aver installato i pacchetti nativi elencati sopra, esegui uno di questi comandi dalla cartella principale del progetto:

Per compilare soltanto l'eseguibile:

```sh
cargo build --release
```

Lo troverai in `target/release/rayetch`.

Per un'installazione vera e propria per l'utente corrente (senza `sudo`), che aggiunga RayEtch al menu delle applicazioni:

```sh
sh scripts/install-linux.sh
```

Lo script esegue `cargo build --release` e installa l'eseguibile in `~/.local/bin`, le icone e l'associazione dei file `.rayetch` nella cartella dati dell'utente, e il lanciatore nel menu delle applicazioni. Se `rayetch` non viene trovato dal terminale, aggiungi `~/.local/bin` al `PATH`. Il computer di destinazione deve avere anche le librerie di sistema necessarie.

Per creare un archivio di distribuzione Linux sul computer Linux di compilazione:

```sh
sh scripts/package-linux-installer.sh
```

L'archivio `.tar.gz` viene creato in `release-archives/`. Sul computer di destinazione, estrailo ed esegui `sh install.sh` dalla cartella estratta per installare RayEtch per l'utente corrente senza `sudo`. Per rimuoverlo, esegui `sh uninstall.sh` dalla stessa cartella. I due computer devono usare la stessa architettura supportata e quello di destinazione deve disporre delle librerie di sistema necessarie.

Su Debian/Ubuntu, Fedora, Arch Linux e openSUSE, esegui invece `sh install-with-dependencies.sh` per installare con `sudo` i pacchetti di runtime comuni prima di installare RayEtch per l'utente corrente. Lo script chiede conferma e richiede repository configurati e accesso alla rete. I pacchetti di sistema rimangono installati dopo `sh uninstall.sh`. Il controllo delle librerie collegate non garantisce il funzionamento dei driver grafici, del portale desktop o la compatibilità con tutte le versioni di Linux.

### Verificare la compilazione

Controlla che la compilazione termini senza errori e avvia l'app o l'eseguibile sul sistema operativo previsto. Se possibile, provalo anche su un altro computer. Le build macOS non sono autenticate da Apple: potrebbe essere necessario autorizzare l'apertura dell'app.

---

## Español

Esta guía explica cómo compilar RayEtch en macOS, Windows y Linux. Siempre que sea posible, compila en el sistema operativo de destino; la compilación cruzada puede requerir herramientas adicionales y no se trata aquí.

### Antes de empezar

Instala Rust y las herramientas nativas que requiera el sistema operativo, como se indica a continuación.

### Instalar Rust y los requisitos de compilación

Instala la versión estable de Rust mediante rustup en cada ordenador de compilación. Rustup instala `rustc`, Cargo y el comando `rustup`.

#### macOS

1. Instala las herramientas de línea de comandos de Xcode de Apple:

   ```sh
   xcode-select --install
   ```

2. Instala Rust desde Terminal:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Cuando aparezca el menú, pulsa **1** y luego **Intro**. Al terminar, ejecuta:

   ```sh
   source "$HOME/.cargo/env"
   ```

3. Cierra y vuelve a abrir Terminal; comprueba `rustc --version` y `cargo --version`. Las herramientas de línea de comandos de Xcode incluyen el compilador de Apple, el SDK, `lipo`, `sips`, `iconutil` y las utilidades de firma necesarias para crear el paquete de la aplicación.

#### Windows

1. Instala **Visual Studio Build Tools** desde <https://visualstudio.microsoft.com/downloads/>. En el instalador, selecciona **Desarrollo para el escritorio con C++**, incluida la cadena de herramientas MSVC y un SDK de Windows.
2. Descarga y ejecuta `rustup-init.exe` desde <https://rustup.rs>. Mantén la cadena estable **MSVC** predeterminada (`x86_64-pc-windows-msvc` en Windows de 64 bits).
3. Abre una nueva ventana de PowerShell y comprueba `rustc --version` y `cargo --version`. Si no se encuentra el enlazador o el compilador de recursos, verifica en el instalador de Build Tools que estén instalados la carga de trabajo de C++ y el SDK de Windows.

#### Linux

Instala primero los paquetes de desarrollo nativos. En Ubuntu/Debian:

```sh
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev libwebkit2gtk-4.1-dev libclang-dev nasm
```

En Fedora:

```sh
sudo dnf install gcc pkgconf systemd-devel gtk3-devel webkit2gtk4.1-devel clang-devel nasm
```

Instala Rust desde una terminal:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Cuando aparezca el menú, pulsa **1** y luego **Intro**. Al terminar, ejecuta:

```sh
source "$HOME/.cargo/env"
```

Abre una terminal nueva y comprueba `rustc --version` y `cargo --version`. Los paquetes nativos proporcionan las herramientas C, GTK3, los encabezados de udev/systemd y `pkg-config` que necesitan las dependencias.

### Compilar RayEtch

Ejecuta los comandos desde la raíz del proyecto, donde está `Cargo.toml`.

#### macOS

Para crear la aplicación para este Mac:

```sh
sh scripts/macos-app.sh
```

Para compilar para una arquitectura concreta:

```sh
sh scripts/macos-app.sh arm
sh scripts/macos-app.sh intel
sh scripts/macos-app.sh universal
```

La aplicación se crea en `dist/RayEtch.app`. El script instala con rustup los targets de Rust que falten y firma la aplicación localmente. Universal incluye Apple Silicon e Intel y requiere las herramientas de línea de comandos de Xcode. Apple no notariza la aplicación resultante.

#### Windows

En un PC con Windows, abre PowerShell en la raíz del proyecto y ejecuta:

```powershell
cargo build --release
```

El ejecutable se crea en `target\release\rayetch.exe`. Si parece que la compilación se ha detenido, comprueba el Administrador de tareas: Rust quizá siga compilando una dependencia. En equipos con poca memoria, limita los procesos de compilación:

```powershell
$env:CARGO_BUILD_JOBS = "2"
cargo build --release
```

Rust debe tener acceso a las herramientas nativas de compilación C++ de MSVC y al compilador de recursos.

#### Linux

En el ordenador Linux, después de instalar los paquetes nativos indicados, ejecuta uno de estos comandos desde la raíz del proyecto:

Para compilar solo el ejecutable:

```sh
cargo build --release
```

Se crea en `target/release/rayetch`.

Para una instalación completa para el usuario actual (sin `sudo`), incluida una entrada en el menú de aplicaciones:

```sh
sh scripts/install-linux.sh
```

El script ejecuta `cargo build --release` e instala el ejecutable en `~/.local/bin`, los iconos y la asociación de archivos `.rayetch` en las carpetas de datos del usuario, y un lanzador en el menú de aplicaciones. Si no se encuentra `rayetch` en la terminal, añade `~/.local/bin` a `PATH`. El equipo de destino también debe tener las bibliotecas de sistema necesarias.

Para crear un archivo de distribución de Linux en el equipo Linux de compilación:

```sh
sh scripts/package-linux-installer.sh
```

El archivo `.tar.gz` se crea en `release-archives/`. En el equipo de destino, extráelo y ejecuta `sh install.sh` desde la carpeta extraída para instalar RayEtch para el usuario actual, sin `sudo`. Para desinstalarlo, ejecuta `sh uninstall.sh` desde esa carpeta. Ambos equipos deben usar la misma arquitectura compatible y el equipo de destino debe tener las bibliotecas del sistema necesarias.

En Debian/Ubuntu, Fedora, Arch Linux y openSUSE, ejecuta en su lugar `sh install-with-dependencies.sh` para instalar con `sudo` los paquetes de ejecución habituales antes de instalar RayEtch para el usuario actual. El script pide confirmación y requiere repositorios configurados y acceso a la red. Los paquetes del sistema permanecen instalados tras `sh uninstall.sh`. La comprobación de bibliotecas enlazadas no garantiza los controladores gráficos, el portal de escritorio ni la compatibilidad con todas las versiones de Linux.

### Verificar la compilación

Comprueba que la compilación termine sin errores y ejecuta la aplicación o el archivo ejecutable en el sistema operativo previsto. Si es posible, pruébalo también en otro ordenador. Apple no notariza las compilaciones de macOS, por lo que quizá tengas que autorizar la aplicación antes de abrirla.

---

## Français

Ce guide explique comment compiler RayEtch sur macOS, Windows et Linux. Dans la mesure du possible, compilez sur le système d'exploitation cible ; la compilation croisée peut nécessiter des outils supplémentaires et n'est pas abordée ici.

### Avant de commencer

Installez Rust et les outils natifs requis par le système d'exploitation, comme indiqué ci-dessous.

### Installer Rust et les prérequis de compilation

Installez la version stable de Rust avec rustup sur chaque ordinateur de compilation. Rustup installe `rustc`, Cargo et la commande `rustup`.

#### macOS

1. Installez les outils de ligne de commande Xcode d'Apple :

   ```sh
   xcode-select --install
   ```

2. Installez Rust depuis Terminal :

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Lorsque le menu apparaît, appuyez sur **1**, puis sur **Entrée**. À la fin, exécutez :

   ```sh
   source "$HOME/.cargo/env"
   ```

3. Fermez puis rouvrez Terminal, et vérifiez `rustc --version` et `cargo --version`. Les outils de ligne de commande Xcode fournissent le compilateur Apple, le SDK, `lipo`, `sips`, `iconutil` et les utilitaires de signature nécessaires au bundle de l'application.

#### Windows

1. Installez les **Visual Studio Build Tools** depuis <https://visualstudio.microsoft.com/downloads/>. Dans l'installateur, sélectionnez **Développement Desktop en C++**, avec la chaîne MSVC et un SDK Windows.
2. Téléchargez et exécutez `rustup-init.exe` depuis <https://rustup.rs>. Gardez la chaîne stable **MSVC** par défaut (`x86_64-pc-windows-msvc` sur Windows 64 bits).
3. Ouvrez une nouvelle fenêtre PowerShell et vérifiez `rustc --version` et `cargo --version`. Si l'éditeur de liens ou le compilateur de ressources est introuvable, vérifiez dans l'installateur Build Tools que la charge de travail C++ et le SDK Windows sont installés.

#### Linux

Installez d'abord les paquets de développement natifs. Sur Ubuntu/Debian :

```sh
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev libwebkit2gtk-4.1-dev libclang-dev nasm
```

Sur Fedora :

```sh
sudo dnf install gcc pkgconf systemd-devel gtk3-devel webkit2gtk4.1-devel clang-devel nasm
```

Installez Rust depuis un terminal :

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Lorsque le menu apparaît, appuyez sur **1**, puis sur **Entrée**. À la fin, exécutez :

```sh
source "$HOME/.cargo/env"
```

Ouvrez un nouveau terminal et vérifiez `rustc --version` et `cargo --version`. Les paquets natifs fournissent les outils C, GTK3, les en-têtes udev/systemd et `pkg-config` requis par les dépendances.

### Compiler RayEtch

Exécutez les commandes depuis la racine du projet, où se trouve `Cargo.toml`.

#### macOS

Pour créer l'application pour ce Mac :

```sh
sh scripts/macos-app.sh
```

Pour compiler pour une architecture précise :

```sh
sh scripts/macos-app.sh arm
sh scripts/macos-app.sh intel
sh scripts/macos-app.sh universal
```

L'application est créée dans `dist/RayEtch.app`. Le script ajoute avec rustup les cibles Rust manquantes et signe l'application localement. Universal inclut Apple Silicon et Intel et nécessite les outils de ligne de commande Xcode. Apple ne notarie pas l'application obtenue.

#### Windows

Sur un PC Windows, ouvrez PowerShell à la racine du projet et exécutez :

```powershell
cargo build --release
```

L'exécutable est créé dans `target\release\rayetch.exe`. Si la compilation semble bloquée, vérifiez le Gestionnaire des tâches : Rust peut être en train de compiler une dépendance. Sur un ordinateur disposant de peu de mémoire, réduisez le nombre de tâches parallèles :

```powershell
$env:CARGO_BUILD_JOBS = "2"
cargo build --release
```

Les outils natifs de compilation C++ MSVC et le compilateur de ressources doivent être accessibles à Rust.

#### Linux

Sur l'ordinateur Linux, après avoir installé les paquets natifs indiqués ci-dessus, exécutez l'une de ces commandes depuis la racine du projet :

Pour compiler uniquement l'exécutable :

```sh
cargo build --release
```

Il est créé dans `target/release/rayetch`.

Pour une installation complète pour l'utilisateur actuel (sans `sudo`), avec une entrée dans le menu des applications :

```sh
sh scripts/install-linux.sh
```

Le script exécute `cargo build --release` et installe l'exécutable dans `~/.local/bin`, les icônes et l'association des fichiers `.rayetch` dans les répertoires de données de l'utilisateur, ainsi qu'un lanceur dans le menu des applications. Si `rayetch` est introuvable dans un terminal, ajoutez `~/.local/bin` au `PATH`. L'ordinateur doit également disposer des bibliothèques système requises.

Pour créer une archive de distribution Linux sur l'ordinateur Linux de compilation :

```sh
sh scripts/package-linux-installer.sh
```

L'archive `.tar.gz` est créée dans `release-archives/`. Sur l'ordinateur cible, extrayez-la et exécutez `sh install.sh` depuis le dossier extrait pour installer RayEtch pour l'utilisateur actuel, sans `sudo`. Pour le désinstaller, exécutez `sh uninstall.sh` depuis ce dossier. Les deux ordinateurs doivent utiliser la même architecture prise en charge et l'ordinateur cible doit disposer des bibliothèques système requises.

Sur Debian/Ubuntu, Fedora, Arch Linux et openSUSE, exécutez plutôt `sh install-with-dependencies.sh` pour installer avec `sudo` les paquets d'exécution courants avant RayEtch pour l'utilisateur actuel. Le script demande confirmation et nécessite des dépôts configurés et un accès réseau. Les paquets système restent installés après `sh uninstall.sh`. La vérification des bibliothèques liées ne garantit pas les pilotes graphiques, le portail de bureau ni la compatibilité avec toutes les versions de Linux.

### Vérifier la compilation

Vérifiez que la compilation se termine sans erreur, puis lancez l'application ou l'exécutable sur le système d'exploitation prévu. Si possible, testez-le également sur un autre ordinateur. Apple ne notarie pas les compilations macOS ; il peut donc être nécessaire d'autoriser l'application avant de l'ouvrir.

---

## Deutsch

Diese Anleitung beschreibt, wie RayEtch unter macOS, Windows und Linux kompiliert wird. Wenn möglich, sollte auf dem jeweiligen Zielbetriebssystem gebaut werden; Cross-Compiling kann zusätzliche Werkzeuge erfordern und wird hier nicht behandelt.

### Vor dem Start

Installiere Rust und die für das Betriebssystem benötigten nativen Werkzeuge wie unten beschrieben.

### Rust und Build-Voraussetzungen installieren

Installiere auf jedem Build-Rechner mit rustup die stabile Rust-Toolchain. Rustup installiert `rustc`, Cargo und den Befehl `rustup`.

#### macOS

1. Installiere Apples Xcode Command Line Tools:

   ```sh
   xcode-select --install
   ```

2. Installiere Rust im Terminal:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Wenn das Menü erscheint, drücke **1** und dann **Eingabetaste**. Führe anschließend aus:

   ```sh
   source "$HOME/.cargo/env"
   ```

3. Schließe das Terminal und öffne es erneut. Prüfe `rustc --version` und `cargo --version`. Die Xcode Command Line Tools enthalten Apples Compiler, SDK, `lipo`, `sips`, `iconutil` und die Signaturwerkzeuge für das App-Bundle.

#### Windows

1. Installiere die **Visual Studio Build Tools** von <https://visualstudio.microsoft.com/downloads/>. Wähle im Installer **Desktopentwicklung mit C++** einschließlich MSVC-Toolchain und Windows SDK aus.
2. Lade `rustup-init.exe` von <https://rustup.rs> herunter und führe es aus. Behalte die standardmäßige stabile **MSVC**-Toolchain bei (`x86_64-pc-windows-msvc` bei 64-Bit-Windows).
3. Öffne ein neues PowerShell-Fenster und prüfe `rustc --version` sowie `cargo --version`. Falls Linker oder Ressourcencompiler fehlen, prüfe im Build-Tools-Installer, ob die C++-Arbeitslast und das Windows SDK installiert sind.

#### Linux

Installiere zuerst die nativen Entwicklungspakete. Unter Ubuntu/Debian:

```sh
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev libwebkit2gtk-4.1-dev libclang-dev nasm
```

Unter Fedora:

```sh
sudo dnf install gcc pkgconf systemd-devel gtk3-devel webkit2gtk4.1-devel clang-devel nasm
```

Installiere Rust im Terminal:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Wenn das Menü erscheint, drücke **1** und dann **Eingabetaste**. Führe anschließend aus:

```sh
source "$HOME/.cargo/env"
```

Öffne ein neues Terminal und prüfe `rustc --version` und `cargo --version`. Die nativen Pakete enthalten die C-Werkzeuge, GTK3, udev/systemd-Header und `pkg-config`, die von Abhängigkeiten benötigt werden.

### RayEtch kompilieren

Führe die Befehle im Projekt-Hauptverzeichnis aus, in dem `Cargo.toml` liegt.

#### macOS

Erstelle die App für diesen Mac:

```sh
sh scripts/macos-app.sh
```

Für eine bestimmte Architektur:

```sh
sh scripts/macos-app.sh arm
sh scripts/macos-app.sh intel
sh scripts/macos-app.sh universal
```

Die App wird unter `dist/RayEtch.app` erstellt. Das Skript ergänzt fehlende Rust-Targets mit rustup und signiert die App lokal. Universal enthält Apple Silicon und Intel und benötigt installierte Xcode Command Line Tools. Die erstellte App ist nicht von Apple notarisiert.

#### Windows

Öffne auf einem Windows-PC PowerShell im Projekt-Hauptverzeichnis und führe Folgendes aus:

```powershell
cargo build --release
```

Die ausführbare Datei wird unter `target\release\rayetch.exe` erstellt. Scheint der Build festzustecken, prüfe den Task-Manager; Rust kompiliert möglicherweise noch eine Abhängigkeit. Bei wenig Arbeitsspeicher lässt sich die Zahl paralleler Build-Prozesse begrenzen:

```powershell
$env:CARGO_BUILD_JOBS = "2"
cargo build --release
```

Die nativen MSVC-C++-Build-Werkzeuge und der Ressourcencompiler müssen für Rust verfügbar sein.

#### Linux

Führe auf dem Linux-Rechner nach der Installation der oben genannten nativen Pakete einen dieser Befehle im Projekt-Hauptverzeichnis aus:

Nur die ausführbare Datei kompilieren:

```sh
cargo build --release
```

Sie wird unter `target/release/rayetch` erstellt.

Für eine vollständige Installation für den aktuellen Benutzer (ohne `sudo`), einschließlich eines Eintrags im Anwendungsmenü:

```sh
sh scripts/install-linux.sh
```

Das Skript führt `cargo build --release` aus und installiert die ausführbare Datei unter `~/.local/bin`, die Symbole und die `.rayetch`-Dateizuordnung in den Datenverzeichnissen des Benutzers sowie einen Starter im Anwendungsmenü. Wenn `rayetch` im Terminal nicht gefunden wird, füge `~/.local/bin` zum `PATH` hinzu. Die benötigten Systembibliotheken müssen auch auf dem Zielrechner vorhanden sein.

So erstellst du ein Linux-Distributionsarchiv auf dem Linux-Buildrechner:

```sh
sh scripts/package-linux-installer.sh
```

Das `.tar.gz`-Archiv wird in `release-archives/` erstellt. Entpacke es auf dem Zielrechner und führe im entpackten Ordner `sh install.sh` aus, um RayEtch ohne `sudo` für den aktuellen Benutzer zu installieren. Mit `sh uninstall.sh` aus demselben Ordner kannst du es wieder entfernen. Beide Rechner müssen dieselbe unterstützte Architektur verwenden; auf dem Zielrechner müssen außerdem die erforderlichen Systembibliotheken vorhanden sein.

Auf Debian/Ubuntu, Fedora, Arch Linux und openSUSE kannst du stattdessen `sh install-with-dependencies.sh` ausführen, um vor der Installation für den aktuellen Benutzer die üblichen Laufzeitpakete mit `sudo` zu installieren. Das Skript fragt nach einer Bestätigung und benötigt konfigurierte Paketquellen und Netzwerkzugriff. Die Systempakete bleiben nach `sh uninstall.sh` installiert. Die Prüfung der verknüpften Bibliotheken garantiert weder funktionierende Grafiktreiber und Desktop-Portale noch Kompatibilität mit allen Linux-Versionen.

### Build überprüfen

Prüfe, ob der Build ohne Fehler abgeschlossen wurde, und starte anschließend die App oder ausführbare Datei auf dem vorgesehenen Betriebssystem. Teste sie nach Möglichkeit auch auf einem zweiten Rechner. macOS-Builds sind nicht von Apple notarisiert; vor dem Öffnen muss die App möglicherweise freigegeben werden.
