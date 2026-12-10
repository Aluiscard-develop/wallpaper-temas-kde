# Paquete de AUR

`PKGBUILD`, `wallux.install` y `.SRCINFO` son lo que se sube a
`ssh://aur@aur.archlinux.org/wallux.git`. La CI (`paquete-arch.yml`) los prueba en un Arch limpio
cada vez que cambian: compila el paquete con el código de la rama, lo revisa con `namcap` y
comprueba que `.SRCINFO` coincide con el `PKGBUILD`.

## Antes de subir una versión

1. La etiqueta `vX.Y.Z` ya está en GitHub (la Release puede seguir en borrador).
2. En este `PKGBUILD`: `pkgver` = la versión nueva y `pkgrel=1`.
3. Cambiar `sha256sums=('SKIP')` por la suma real del archivo de la etiqueta. En un Arch:
   `updpkgsums` (de `pacman-contrib`) la escribe sola.
4. `makepkg --printsrcinfo > .SRCINFO`.
5. Probar en limpio: `extra-x86_64-build` (de `devtools`) o, como mínimo, `makepkg -si`.

## Primera subida

- Comprobar en <https://aur.archlinux.org/packages/wallux> que el nombre está libre. Si no, usar
  otro (`wallux-bin` no: ese nombre es para paquetes que no compilan).
- La cuenta de AUR necesita una clave SSH propia.
- `git clone ssh://aur@aur.archlinux.org/wallux.git`, copiar los tres archivos, `git add`, commit
  y `git push`.

## Si el repositorio cambia de nombre

Cambiar `url` (y con ella `source`) y volver a generar `.SRCINFO`. La función `_raiz` busca la
carpeta del archivo por la versión, así que el resto del `PKGBUILD` no cambia.
