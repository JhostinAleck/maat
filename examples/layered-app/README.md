# layered-app

A deliberately broken example for MAAT. `src/domain/order.ts` imports from the infrastructure layer, which the organization policy forbids.

```bash
git init && git add -A && git commit -m init
maat check            # exit 10: architecture.layers fails, with file, line and help
maat gate evaluate merge
```

Fix: the domain declares an `OrderRepository` port, the application layer depends only on that port, and the infrastructure layer implements it. Moving the import to the application layer is not enough: the policy forbids that too. Run `maat check` again after the fix.
