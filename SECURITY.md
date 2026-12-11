# Seguridad

Wallux lee fondos del Workshop de Steam, que puede subir cualquiera, así que trata sus archivos
como no fiables: los lectores rechazan los datos rotos en vez de caerse, los guiones de las escenas
corren con límite de tiempo, memoria y pila, y los servicios de systemd van con permisos mínimos.
No usa la red ni envía datos.

## Avisar de un fallo de seguridad

Si encuentras una forma de que un fondo cuelgue, tumbe o haga algo más que pintarse, **no abras un
issue público**: usa «Report a vulnerability» en la pestaña *Security* del repositorio. Contesto en
cuanto pueda y, cuando esté arreglado, se cuenta en las notas de la versión.

## Reporting a vulnerability

Wallux reads Steam Workshop wallpapers, which anyone can upload, so it treats them as untrusted.
If you find a way for a wallpaper to hang, crash or do anything beyond being drawn, please do not
open a public issue: use "Report a vulnerability" in the repository's *Security* tab.
