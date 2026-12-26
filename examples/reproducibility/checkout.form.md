# Резервирование товара

```forma
import bank.stock { Stock }
```

```forma
scenario checkout for Orders.submit {
    let first = Stock.reserve(:id)
    match :first.state {
        available => {}
        unavailable => {
            let retry = Stock.reserve(:id)
            match :retry.state {
                available => {}
                unavailable => {
                    let released = Stock.release(:id)
                }
            }
        }
    }
}

implement Orders.submit {
    let first = Stock.reserve(:id)
}
```
