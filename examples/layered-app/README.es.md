# layered-app

Un ejemplo roto a propósito para MAAT. `src/domain/order.ts` importa desde la capa de infraestructura, algo que la política de la organización prohíbe.

```bash
git init && git add -A && git commit -m init
maat check            # código 10: architecture.layers falla, con archivo, línea y ayuda
maat gate evaluate merge
```

Corrección: el dominio declara un puerto `OrderRepository`, la capa de aplicación depende solo de ese puerto y la capa de infraestructura lo implementa. Mover el import a la capa de aplicación no basta: la política también lo prohíbe. Después de corregirlo, vuelve a ejecutar `maat check`.
