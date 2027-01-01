# RayEtch

[English](README.md) · [Italiano](README.it.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [简体中文](README.zh-CN.md)

<p align="center"><img src="assets/rayetch-workspace.png" alt="Espacio de trabajo de RayEtch" width="100%"></p>

⬇️ **[Descargar la última versión](https://github.com/areax99/RayEtch/releases)** · [Sitio web](https://areax99.github.io/RayEtch/)

RayEtch es una aplicación de escritorio para corte y grabado láser, con un flujo de trabajo similar al de LightBurn: diseñar, organizar capas, configurar los parámetros de procesamiento, previsualizar el trabajo y enviarlo a un láser compatible.

Desarrollada en **Rust**.

## Funciones

- **Diseño y edición:** formas vectoriales, texto, cambio de tamaño, rotación, reflejo, alineación, distribución, agrupación y deshacer/rehacer.
- **Herramientas de formas:** combinar formas, crear contornos desplazados y medir distancias.
- **Procesamiento por capas:** 30 capas de procesamiento y dos capas de herramientas excluidas de la salida, con ajustes de velocidad, potencia, pasadas e intervalo de barrido.
- **Corte y grabado:** modos Línea, Relleno, Relleno con desplazamiento e Imagen; procesamiento de imágenes por umbral, tramado y escala de grises.
- **Importación:** SVG, DXF, formatos de imagen habituales y otros formatos vectoriales, de proyecto, 3D y PCB, con distintos niveles de compatibilidad.
- **xTool y LightBurn:** importa las formas vectoriales de los proyectos de xTool (`.xs`, `.xcs`). Abre los proyectos de LightBurn (`.lbrn`, `.lbrn2`) con sus grupos y ajustes de capa.
- **Proyectos y exportación:** guardar y abrir proyectos `.rayetch`; exportar SVG y G-code.
- **Vista previa:** trayectorias animadas, desplazamientos sin grabado, visualización de la potencia y estimación de los tiempos de procesamiento.
- **Control del láser:** conexión serie con controladores GRBL, GRBL-M3 y grblHAL; búsqueda de dispositivos, configuración manual, movimientos manuales, encuadre e inicio, pausa y detención del trabajo.
- **Herramientas de calibración:** cuadrículas de prueba de materiales y pruebas del intervalo de barrido.
- **Idiomas:** inglés, italiano, español, francés, alemán y chino simplificado.

## Compilar desde el código fuente

¿Quieres compilar RayEtch por tu cuenta? Consulta la [guía de compilación](RELEASE-GUIDE.md) para instalar Rust y ver las instrucciones para macOS, Windows y Linux.

## Aviso de Windows al descargar

RayEtch todavía no tiene firma digital, por lo que Windows puede avisar de que el archivo *no se descarga habitualmente*. Significa que el archivo es nuevo y poco difundido, no que se haya encontrado un virus.

1. **En Edge:** abre la lista de descargas, pasa el ratón sobre el archivo y elige **… → Conservar**, luego **Mostrar más → Conservar de todos modos**.
2. **Al iniciar,** si aparece *"Windows protegió su PC"*, elige **Más información → Ejecutar de todas formas**.

Hazlo solo con archivos de la [página oficial de versiones](https://github.com/areax99/RayEtch/releases). Si Windows indica el nombre de un virus, no abras el archivo y [avísanos](https://github.com/areax99/RayEtch/issues).

## Abrir RayEtch en macOS

La aplicación para macOS no está notarizada por Apple, por lo que macOS puede bloquearla la primera vez que la abras. Descárgala desde la [página oficial de versiones](https://github.com/areax99/RayEtch/releases): la versión Universal es compatible con Mac Apple Silicon e Intel.

1. Descomprime el archivo ZIP y mueve **RayEtch.app** a **Aplicaciones**.
2. Haz doble clic en la aplicación. Si macOS la bloquea, cierra el aviso.
3. Abre **Ajustes del Sistema → Privacidad y seguridad**, desplázate hasta **Seguridad** y haz clic en **Abrir igualmente** junto al aviso de RayEtch.
4. Si se solicita, autentícate y confirma con **Abrir**.

El botón está disponible durante aproximadamente una hora después del intento bloqueado; si desaparece, intenta abrir la aplicación de nuevo. Después de autorizarla, normalmente podrás abrirla con doble clic. Si macOS advierte de malware o de una aplicación dañada, no ignores el aviso: comprueba la descarga y contacta con el desarrollador. Consulta el [soporte técnico de Apple](https://support.apple.com/es-es/102445).

## Flujo de trabajo habitual

1. Crea un diseño con las herramientas de dibujo o importa un archivo existente.
2. Organiza las formas en capas y configura los parámetros de corte o grabado de cada capa.
3. Revisa las trayectorias y el tiempo estimado en la vista previa; después, conecta un láser compatible para encuadrar o ejecutar el trabajo.

## Estado beta y compatibilidad

RayEtch está en fase beta. Las funciones pueden cambiar, pueden producirse errores y la importación puede no conservar todos los elementos o ajustes. No se garantiza la compatibilidad completa con los proyectos, las funciones o el hardware admitidos por LightBurn. Los tiempos de procesamiento son estimaciones.

## Seguridad

Comprueba siempre la vista previa, el área de trabajo, la velocidad y la potencia antes de iniciar un trabajo. Utiliza protección ocular y ventilación adecuadas, sigue las instrucciones de seguridad de la máquina y nunca dejes un láser en funcionamiento sin supervisión.

LightBurn es una marca de su respectivo titular. RayEtch no está afiliado a LightBurn ni cuenta con su aprobación.

## Licencia

Copyright 2026 servimmagine. RayEtch se distribuye bajo la [licencia Apache 2.0](LICENSE); consulta también [NOTICE](NOTICE). Los componentes de terceros siguen sujetos a sus respectivas licencias.
