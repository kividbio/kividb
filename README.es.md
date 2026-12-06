<p align="center">
  <a href="https://kividb.io"><img src="assets/banner.svg" alt="KiviDB: la base de datos en memoria para IA y aplicaciones en tiempo real. Compatible con Redis, búsqueda vectorial integrada." width="100%"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <a href="README.zh.md">简体中文</a> · <b>Español</b> 
</p>

<p align="center">
  <a href="https://github.com/kividbio/kividb/actions/workflows/ci.yml"><img src="https://github.com/kividbio/kividb/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI"></a>
  <a href="https://github.com/kividbio/kividb/releases/latest"><img src="https://img.shields.io/github/v/release/kividbio/kividb?sort=semver" alt="Última versión"></a>
  <a href="https://hub.docker.com/r/kividb/kividb"><img src="https://img.shields.io/docker/pulls/kividb/kividb" alt="Descargas de Docker"></a>
  <a href="https://artifacthub.io/packages/helm/kividb-operator/kividb-operator-chart"><img src="https://img.shields.io/endpoint?url=https://artifacthub.io/badge/repository/kividb-operator" alt="Artifact Hub"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/kividbio/kividb" alt="Licencia: AGPL-3.0"></a>
  <a href="https://github.com/kividbio/kividb/discussions"><img src="https://img.shields.io/github/discussions/kividbio/kividb" alt="Discusiones"></a>
  <a href="https://discord.com/invite/ZcMxFeSAPA"><img src="https://img.shields.io/badge/chat-Discord-5865F2?logo=discord&logoColor=white" alt="Discord"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/309924?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-309924" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/trendshift/repositories/309924/daily?language=Rust" alt="kividbio%2Fkividb | Trendshift" width="250" height="55"/></a></p>

**KiviDB** es una alternativa multihilo de alto rendimiento a Redis® y Valkey, desarrollada en Rust. Al implementar los protocolos de Redis (RESP2 y RESP3), es compatible de forma transparente con tus clientes actuales, `redis-cli` y librerías existentes sin necesidad de modificar el código, sumando además búsqueda vectorial y de texto completo de forma nativa.

Su arquitectura clave-valor en memoria particionada (*sharded*) aprovecha al máximo todos los núcleos disponibles, garantizando la persistencia de datos mediante *snapshots* y, de forma opcional, registros *append-only* (AOF).

En una instancia *bare metal* de 32 núcleos en AWS, KiviDB 1.2.0 alcanza **21,2 millones de operaciones `GET` con *pipelining* por segundo (9 veces más rápido que Redis 8.10 y 2,3 veces más que Dragonfly)**, superando también a Garnet con una latencia p99 de 0,36 ms ([ver benchmarks](#rendimiento)).

## Instalación

**Debian y Ubuntu (apt)**

```bash
sudo apt update && sudo apt install -y ca-certificates curl
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://packages.kividb.io/kividb.gpg | sudo tee /etc/apt/keyrings/kividb.gpg > /dev/null
echo "deb [signed-by=/etc/apt/keyrings/kividb.gpg] https://packages.kividb.io/deb stable main" \
  | sudo tee /etc/apt/sources.list.d/kividb.list > /dev/null
sudo apt update && sudo apt install -y kividb
```

**Fedora, RHEL y compatibles, Amazon Linux 2023 (dnf)**

```bash
sudo curl -fsSL -o /etc/yum.repos.d/kividb.repo https://packages.kividb.io/kividb.repo
sudo dnf install -y kividb
```

**macOS, Cargo y Docker**

```bash
brew install kividbio/tap/kividb                  # macOS (Homebrew)
cargo install --locked kividb                     # Linux y macOS, desde crates.io
docker run -d -p 6380:6380 -v kividb-data:/home/kividb kividb/kividb:v1.2.2
```

Las imágenes de Docker están publicadas en Docker Hub y en GitHub Container Registry (`ghcr.io/kividbio/kividb`), con las etiquetas `v1.2.2`, `1.2` y `latest`; son *distroless* (no incluyen *shell*). Los datos se guardan en `/home/kividb`: si no montas un volumen ahí, se pierden cuando eliminas o recreas el contenedor.

Los repositorios de `apt` y `dnf` están firmados con la clave `6492 17DE 0F7F D7DB 3D7B  AC3A E21D 8F6E DDE5 F489`; revísala antes de instalar. En [docs/INSTALL.md](docs/INSTALL.md) se explica cómo verificarla, qué instalan los paquetes, cómo manejar actualizaciones y *pinning*, las variantes con Lua y TLS, los paquetes `.tar.gz`, `.deb` y `.rpm` en [GitHub Releases](https://github.com/kividbio/kividb/releases) y cómo comprobar una descarga. Para compilarlo por tu cuenta, consulta [docs/BUILDING.md](docs/BUILDING.md).

## Inicio rápido

Los paquetes de `apt` y `dnf` inician KiviDB como un servicio de `systemd` en `127.0.0.1:6380`. En los demás casos, inícialo manualmente:

```bash
kividb                                   # escucha en 0.0.0.0:6380
redis-cli -p 6380 PING                   # PONG
redis-cli -p 6380 SET greeting hello     # OK
redis-cli -p 6380 GET greeting           # "hello"
```

KiviDB escucha en el puerto **6380**, no en el **6379** de Redis, para que ambos puedan ejecutarse en paralelo; apunta tu cliente a ese puerto o pasa `--port 6379`. El [modo protegido](docs/CONFIGURATION.md#protected-mode) viene activado por defecto: hasta que configures una contraseña o una dirección *bind*, solo podrán conectarse clientes en la misma máquina. En [docs/CONFIGURATION.md](docs/CONFIGURATION.md) figuran los parámetros, el archivo de configuración, TLS, logs y la comprobación de actualizaciones al iniciar.

## Rendimiento

<a href="assets/benchmarks/1.2.0/kividb-1.2.0-benchmarks.mp4">
  <img src="assets/benchmarks/1.2.0/kividb-1.2.0-benchmarks.webp" alt="KiviDB 1.2.0 frente a Garnet, Dragonfly, Redis, Redis Cluster y Valkey: rendimiento, latencia, MSET, memoria, snapshots y búsqueda vectorial" width="720">
</a>

*KiviDB 1.2.0 frente a Garnet, Dragonfly, Redis, Redis Cluster y Valkey. Haz clic para ver el video en resolución completa.*

En [docs/PERFORMANCE.md](docs/PERFORMANCE.md) se incluye la tabla y metodología en *bare metal*, la batería completa en VMs de Azure, los casos donde KiviDB queda por detrás, ejecuciones anteriores y revisiones independientes.

## Características

- **Compatible con Redis 8.10**: *strings*, *lists*, *hashes*, *sets*, *sorted sets*, *streams*, *bitmaps*, HyperLogLog, geolocalización, *pub/sub* y transacciones sobre RESP2 y RESP3 ([COMMANDS.md](COMMANDS.md), [diferencias](docs/COMPATIBILITY.md))
- **Búsqueda y vectores**: comandos `FT.*` al estilo Redis Stack para búsqueda de texto completo, etiquetas, valores numéricos y vectores (FLAT / HNSW), además de conjuntos vectoriales ([docs/SEARCH.md](docs/SEARCH.md))
- **JSON y series temporales**: comandos `JSON.*` y `TS.*`
- **Persistencia**: *snapshots* (`dump.kdb`) y un archivo *append-only* opcional ([docs/PERSISTENCE.md](docs/PERSISTENCE.md))
- **Replicación y clúster**: `--replicaof` y modo clúster con *gossip*, detección de fallos y *failover*
- **Seguridad**: usuarios ACL, `requirepass`, modo protegido y TLS con certificados de cliente en las compilaciones `tls` y `full`
- **Scripts en Lua**: `EVAL`, `FUNCTION` y `FCALL` en las compilaciones `lua` y `full` ([docs/BUILDING.md](docs/BUILDING.md#builds))
- **Kubernetes**: el [operador de KiviDB](https://github.com/kividbio/kividb-operator)

## Documentación

> [!NOTE]
> Algunos enlaces de este documento apuntan a archivos de documentación (`docs/*.md`, `COMMANDS.md`, `CONTRIBUTING.md`, etc.) que se encuentran actualmente en inglés.

[Instalación](docs/INSTALL.md) · [Compilación desde el código fuente](docs/BUILDING.md) ·
[Ejecución y configuración](docs/CONFIGURATION.md) · [Persistencia](docs/PERSISTENCE.md) ·
[Migración desde Redis](docs/MIGRATING_FROM_REDIS.md) ·
[Compatibilidad y diferencias](docs/COMPATIBILITY.md) · [Comandos](COMMANDS.md) ·
[Ejemplos de clientes](examples/clients/) · [Búsqueda vectorial](docs/SEARCH.md) ·
[Rendimiento](docs/PERFORMANCE.md) · [Logs](docs/LOGGING.md) y [errores](docs/ERRORS.md) ·
[FAQ](docs/FAQ.md) · [Changelog](CHANGELOG.md) ·
[Releases](https://github.com/kividbio/kividb/releases) · Sitio web: [kividb.io](https://kividb.io)

## Contribuir

Las contribuciones son bienvenidas. Revisa [CONTRIBUTING.md](CONTRIBUTING.md) para saber cómo compilar, probar y enviar cambios. Las contribuciones se aceptan bajo el [Acuerdo de Licencia de Contribuidor (CLA)](CLA.md), que firmas en tu primer *pull request*.

¿Tienes dudas, ideas o quieres hablar con los mantenedores? Únete a nosotros en [Discord](https://discord.com/invite/ZcMxFeSAPA) o abre un hilo en [Discusiones](https://github.com/kividbio/kividb/discussions).

Por favor, sigue el [Código de Conducta](CODE_OF_CONDUCT.md). El [Changelog](CHANGELOG.md) enumera lo que cambió en cada versión.

## Seguridad

Por favor, **no** reportes vulnerabilidades de seguridad en *issues* públicos. Consulta [SECURITY.md](SECURITY.md) para saber cómo reportarlas de forma privada.

## Licencia

Copyright (c) 2026 KIVIDB PRIVATE LIMITED.

KiviDB es software de código abierto bajo la licencia **[GNU Affero General Public License, versión 3](LICENSE)** (AGPL-3.0-only), aprobada por OSI. Puedes usarlo, modificarlo y redistribuirlo bajo sus términos. Consulta [NOTICE](NOTICE).

**Usar KiviDB no coloca tu aplicación bajo la AGPL.** Una aplicación que se comunica con KiviDB por red, a través de cualquier cliente de Redis, es un programa independiente: puedes ejecutar KiviDB sin modificar como base de datos en cualquier producto, abierto o cerrado, comercial o no, sin ninguna obligación sobre el código de tu aplicación. La AGPL pide una cosa adicional respecto a la GPL: si **modificas el propio KiviDB** y permites que terceros usen tu versión modificada a través de la red (por ejemplo, como servicio alojado), debes ofrecerles el código fuente de tu KiviDB modificado.

**Licencia comercial.** KIVIDB PRIVATE LIMITED es propietaria de los derechos de autor de KiviDB y también lo ofrece bajo una licencia comercial, para organizaciones que no puedan usar software AGPL o que quieran modificar o integrar KiviDB sin publicar sus cambios. Escribe a support@kividb.io.

**Nuestro compromiso.** Cada versión de KiviDB que publiquemos bajo AGPLv3 seguirá disponible bajo AGPLv3. El [Acuerdo de Licencia de Contribuidor (CLA)](CLA.md) nos permite ofrecer la licencia comercial en paralelo; no es una forma de retirar la versión de código abierto.

Las preguntas sobre la licencia se responden en el [FAQ](docs/FAQ.md#licensing).

## Marcas registradas

Redis® es una marca registrada de Redis Ltd. Todos los derechos correspondientes están reservados a Redis Ltd. Cualquier uso por parte de KiviDB tiene fines estrictamente referenciales y no indica patrocinio, respaldo ni afiliación entre Redis y KiviDB. KiviDB no está afiliado a Redis Ltd. Otros nombres mencionados son marcas registradas de sus respectivos propietarios.