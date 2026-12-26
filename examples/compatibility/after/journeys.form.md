# Перевод между счетами

```forma
import bank.capabilities { Transfers, Antifraud, Ledger, Decision }

scenario own_transfer for Transfers.create {
    let verdict = Antifraud.check(:order)
    match :verdict.decision {
        approved => {
            let posting = Ledger.transfer(:order)
        }
        rejected => {}
        manual_review => {}
    }
}
```
