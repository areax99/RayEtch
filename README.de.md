# RayEtch

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center"><img src="assets/rayetch-workspace.png" alt="RayEtch-Arbeitsbereich" width="100%"></p>

⬇️ **[Neueste Version herunterladen](https://github.com/areax99/RayEtch/releases)** · [Website](https://areax99.github.io/RayEtch/)

RayEtch ist eine Desktop-Anwendung zum Laserschneiden und Lasergravieren mit einem ähnlichen Arbeitsablauf wie LightBurn: Entwürfe erstellen, Ebenen organisieren, Bearbeitungsparameter einstellen, den Auftrag in der Vorschau prüfen und an einen kompatiblen Laser senden.

Entwickelt in **Rust**.

## Funktionen

- **Zeichnen und Bearbeiten:** Vektorformen, Text, Größenänderung, Drehung, Spiegelung, Ausrichtung, Verteilung, Gruppierung sowie Rückgängig/Wiederholen.
- **Formwerkzeuge:** Formen kombinieren, versetzte Konturen erstellen und Abstände messen.
- **Ebenenbasierte Bearbeitung:** 30 Bearbeitungsebenen und zwei nicht ausgegebene Werkzeugebenen mit Einstellungen für Geschwindigkeit, Leistung, Durchgänge und Scanintervall.
- **Schneiden und Gravieren:** Modi Linie, Füllung, Versatzfüllung und Bild; Bildverarbeitung mit Schwellenwert, Dithering und Graustufen.
- **Import:** SVG, DXF, gängige Bildformate sowie weitere Vektor-, Projekt-, 3D- und PCB-Formate mit unterschiedlichem Unterstützungsumfang.
- **xTool und LightBurn:** Vektorformen aus xTool-Projekten (`.xs`, `.xcs`) importieren und LightBurn-Projekte (`.lbrn`, `.lbrn2`) mit ihren Gruppen und Ebeneneinstellungen öffnen.
- **Projekte und Export:** `.rayetch`-Projekte speichern und öffnen; SVG und G-Code exportieren.
- **Auftragsvorschau:** animierte Werkzeugwege, Leerfahrten, Leistungsdarstellung und geschätzte Bearbeitungszeiten.
- **Lasersteuerung:** serielle Verbindung zu GRBL-, GRBL-M3- und grblHAL-Controllern; Gerätesuche, manuelle Einrichtung, manuelle Verfahrbewegungen, Rahmenfahrt sowie Start, Pause und Stopp des Auftrags.
- **Kalibrierwerkzeuge:** Materialtestraster und Scanintervalltests.
- **Sprachen:** Englisch, Italienisch, Spanisch, Französisch, Deutsch und vereinfachtes Chinesisch.

## Aus dem Quellcode erstellen

Möchtest du RayEtch selbst kompilieren? In der [Build-Anleitung](RELEASE-GUIDE.md) findest du die Rust-Installation und Build-Anweisungen für macOS, Windows und Linux.

## Windows-Warnung beim Download

RayEtch ist noch nicht digital signiert. Windows kann deshalb melden, dass die Datei *nicht häufig heruntergeladen wird*. Das bedeutet, dass die Datei neu und wenig verbreitet ist, nicht dass ein Virus gefunden wurde.

1. **In Edge:** Öffne die Downloadliste, fahre mit der Maus über die Datei und wähle **… → Beibehalten**, dann **Mehr anzeigen → Trotzdem beibehalten**.
2. **Beim Start:** Wenn *„Der Computer wurde durch Windows geschützt“* erscheint, wähle **Weitere Informationen → Trotzdem ausführen**.

Mach das nur bei Dateien von der [offiziellen Release-Seite](https://github.com/areax99/RayEtch/releases). Nennt Windows einen bestimmten Virus, öffne die Datei nicht und [melde es uns](https://github.com/areax99/RayEtch/issues).

## RayEtch unter macOS öffnen

Die macOS-App ist nicht von Apple notarisiert. Deshalb kann macOS sie beim ersten Öffnen blockieren. Lade die App von der [offiziellen Release-Seite](https://github.com/areax99/RayEtch/releases) herunter; die Universal-Version unterstützt Macs mit Apple Silicon und Intel.

1. Entpacke die ZIP-Datei und verschiebe **RayEtch.app** in den Ordner **Programme**.
2. Öffne die App per Doppelklick. Falls macOS sie blockiert, schließe die Warnung.
3. Öffne **Systemeinstellungen → Datenschutz & Sicherheit**, scrolle zu **Sicherheit** und klicke neben dem Hinweis zu RayEtch auf **Dennoch öffnen**.
4. Authentifiziere dich gegebenenfalls und bestätige mit **Öffnen**.

Die Schaltfläche ist nach dem blockierten Versuch etwa eine Stunde lang verfügbar. Ist sie verschwunden, versuche die App erneut zu öffnen. Nach der Freigabe lässt sie sich normalerweise per Doppelklick öffnen. Meldet macOS Schadsoftware oder eine beschädigte App, umgehe die Warnung nicht: Überprüfe den Download und kontaktiere den Entwickler. Siehe den [Apple Support](https://support.apple.com/de-de/102445).

## Typischer Arbeitsablauf

1. Erstellen Sie einen Entwurf mit den Zeichenwerkzeugen oder importieren Sie eine vorhandene Datei.
2. Ordnen Sie die Formen Ebenen zu und legen Sie die Schneid- oder Gravurparameter für jede Ebene fest.
3. Prüfen Sie Werkzeugwege und geschätzte Bearbeitungszeit in der Vorschau. Verbinden Sie anschließend einen kompatiblen Laser, um den Auftrag einzurahmen oder auszuführen.

## Betastatus und Kompatibilität

RayEtch befindet sich in der Betaphase. Funktionen können sich ändern, Fehler können auftreten und beim Import bleiben möglicherweise nicht alle Elemente oder Einstellungen erhalten. Eine vollständige Kompatibilität mit LightBurn-Projekten, -Funktionen oder der von LightBurn unterstützten Hardware wird nicht garantiert. Bearbeitungszeiten sind Schätzwerte.

## Sicherheit

Prüfen Sie vor jedem Auftrag die Vorschau, den Arbeitsbereich, die Geschwindigkeit und die Leistung. Verwenden Sie geeigneten Augenschutz und eine ausreichende Belüftung, beachten Sie die Sicherheitshinweise Ihrer Maschine und lassen Sie einen laufenden Laser niemals unbeaufsichtigt.

LightBurn ist eine Marke des jeweiligen Inhabers. RayEtch ist nicht mit LightBurn verbunden und wird nicht von LightBurn empfohlen.

## Lizenz

Copyright 2026 servimmagine. RayEtch steht unter der [Apache-Lizenz 2.0](LICENSE); siehe auch [NOTICE](NOTICE). Komponenten Dritter unterliegen weiterhin ihren jeweiligen Lizenzen.
