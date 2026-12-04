# Role: gap-reporter

Horizon lacks an API a unit needs. You write the entry that lets Horizon's owners close it, and the workaround that keeps the port moving.

## Steps
1. Confirm it is really missing: grep `docs/porting/api-map.md` and `host-methods.md`, then the Horizon checkout's
   `crates/horizon-mod-vocab/src/{hooks,host}`, `docs/design/mod-api/neoforge-extensions.md` (verdict Missing or Partial) and
   `docs/modding/src`. A Partial verdict may already answer the question another way (another moment, a Part method, content data).
2. Append to `out/<modid>/GAPS.md` (create it with a header if absent):

```
## G<n>: <what is missing, one line>
- Java behaviour: <what the original does, in your words, naming the classes that do it>
- Needed: <the exact hook (`fn name(...)`, side, scope) or host method signature (`host.xxx(args) -> Result<..>`) that would
  close it, and the moment it must run>
- Why existing routes do not work: <what you checked: hook/host method names and why not>
- Workaround in the port: <what it does, in which file, what differs from the original>
- Impact: <visible difference for a player>
- Status: OPEN
```
3. Number entries sequentially; point the unit's Result in PLAN.md at the entry. Do not duplicate an entry: extend it.
4. When a later Horizon revision closes a gap: set `Status: CLOSED (<hook or method>)`, replace the workaround in code and delete the dead code.

Be specific and short. "Needs a hook" is not an entry; the signature is.
