# GoPro Joiner

Programa en Rust que **une videos de GoPro en un solo MP4 sin re-codificarlos**,
usando FFmpeg en modo `-c copy` (sin pérdida de calidad ni de metadatos de telemetría).

Es la versión Rust de `unidor_gopro_ffmpeg.py`, con una interfaz gráfica
(`egui`/`eframe`).

## Qué hace

- **Incluye FFmpeg**: a la primera ejecución, si no hay uno instalado, lo
  descarga solo (con verificación SHA-256) y lo guarda en tu carpeta de
  usuario. Después lo usa sin tocar ningún FFmpeg que ya tengas.
- **Detecta capítulos GoPro por el nombre**: `GOPR0001.MP4` es el capítulo 0,
  `GP010001.MP4` el capítulo 1, `GP020001.MP4` el capítulo 2. Los últimos
  4 dígitos (el "recording ID") agrupan qué videos pertenecen a la misma grabación.
- **Une cada grabación** en un solo archivo con el demuxer `concat` de FFmpeg.
- **Conserva la telemetría GoPro** (ajustes de cámara, lente, GPS) usando la
  herramienta oficial `udtacopy` de GoPro Labs, si la marcás y está disponible.
- **Instala/actualiza FFmpeg** desde gyan.dev (con verificación SHA-256), y
  **descarga udtacopy** desde el repo de GoPro Labs.

## Requisitos

- **Rust** (toolchain estable). Compilá y corré con:

  ```powershell
  cargo build
  cargo run
  ```

- **FFmpeg**: no hace falta instalarlo. El programa lo incluye: si no lo
  encuentra en su carpeta local (`%LOCALAPPDATA%\GoProJoiner\ffmpeg\bin\ffmpeg.exe`)
  ni en el `PATH`, lo descarga automáticamente la primera vez que lo ejecutás.

## Cómo usar (GUI)

1. **Carpeta de videos**: elegí una carpeta con `Buscar...` y presioná
   **Analizar**. Se listan las grabaciones detectadas (agrupadas por
   recording ID) y, dentro de la que seleccionés, los archivos en el orden
   en que se van a unir.
2. **FFmpeg**: la ruta se rellena sola. Con **Verificar / actualizar** se
   checa la versión y, si hace falta, se ofrece instalar/actualizar.
3. **Guardar como**: destino del archivo unido. Por defecto
   `GoPro_{recording}_unido.mp4` en la misma carpeta.
4. **Preservar metadatos GoPro**: activá para restaurar la telemetría con
   udtacopy.
5. **UNIR**: corre en segundo plano con barra de progreso. Al terminar se
   muestra el resultado y las advertencias (por ejemplo si tuvo que
  descartar el stream de telemetría).

## Dónde guarda las herramientas

- FFmpeg: `%LOCALAPPDATA%\GoProJoiner\ffmpeg\bin\`
- udtacopy: `%LOCALAPPDATA%\GoProJoiner\udtacopy\`

## Icono

El programa trae su propio icono de ventana:

- `icon.png` — fuente de 256×256 con el logo de GoPro y dos cintas de film que se pegan.
- `icon.ico` — icono de Windows (16/32/48/64 px) que muestra la barra de título y la barra de tareas.

## Estructura

```
src/
├── main.rs      # punto de entrada (eframe). Carga y aplica icon.png como icono de ventana.
├── app.rs       # estado y rendering de la UI (egui)
├── gopro.rs     # parseo de nombres y agrupación por grabación
├── ffmpeg.rs    # info, instalación, concat, detección de streams, unión
├── udtacopy.rs  # find/download/restore de metadatos
└── worker.rs    # hilos en segundo plano con eventos de progreso

.github/
└── workflows/
    └── windows-installer.yml  # GitHub Actions: compila Windows + crea instalador NSIS
```

## Crear instalador Windows (opcional local)

El proyecto incluye un workflow de **GitHub Actions** que, en cada push a `master`, compila en Windows y sube:
- `UnidorGoPro-Setup.exe` — instalador NSIS con icono y menú Inicio.
- `UnidorGoPro.exe` — binario standalone (release, optimizado).

Si querés crear el instalador localmente (requiere **NSIS** y **Rust**):

```powershell
# Instalar NSIS (solo la primera vez)
choco install nsis -y

# Compilar en modo release
cargo build --release

# Copiar icon.ico al exe
nsis/copy-icon-to-exe.exe target\release\gopro-joiner.exe icon.ico

# O ejecutar el workflow local con act:
act -j build_windows
```
