# Change impact and compatibility

Use `refs` to locate uses of one declaration. Use `diff` to compare two valid documents or projects and identify affected rules, fields and callers.

```sh
forma refs examples/income.form.md eligible
forma diff examples/income.form.md examples/income-edited.form.md
```

The second document excludes code `309` from `eligible`. The report identifies the dependent filter `incomes` and aggregate `income`. Warning W210 points to a value the filter can no longer receive.

## Service changes

```sh
forma diff examples/deployment/banking.toml examples/deployment/accounting.toml
forma diff examples/contracts/http.toml examples/contracts/kafka.toml
```

Placement changes can turn local calls into cross-service calls. Transport changes can affect consumers even when the logical signature stays the same. The comparison reports these effects separately.

## CI checks

```sh
forma check examples/compatibility/before/forma.toml --level deployment --strict
forma check examples/compatibility/after/forma.toml --level deployment --strict
forma diff examples/compatibility/before/forma.toml examples/compatibility/after/forma.toml --fail-on-breaking
```

Both checks succeed. The comparison exits with code 1. The [consumer](../examples/compatibility/before/journeys.form.md) handles two decisions. The [candidate model](../examples/compatibility/after/modules.form) also allows `manual_review`, so the consumer's `match` is incomplete.

Forma checks the original scenarios and implementations against candidate definitions. Coverage is limited to consumers included in the inputs. `--fail-on-breaking` fails on confirmed logical or transport incompatibilities. Ownership, delivery guarantees and algorithm changes alone require review and do not trigger this flag.

[Command line](cli.md) · [Project overview](../README.md)
