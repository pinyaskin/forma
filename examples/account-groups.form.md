# Группы счетов

Пользователь задаёт порядок счетов в мобильном приложении. В каждой группе важен относительный порядок оставшихся счетов.

## Данные

```forma
type client_id = string {
    length <= 25
}
type account_id = long

entity account {
    id: account_id
}

entity account_group {
    @title "Название группы"
    group: string
    @title "Счета в порядке отображения"
    accounts: list[account_id]
}

type account_groups = list[account_group]

resource analytics_db: postgres {
    table analytics_groups {
        client_id primary key varchar(25): client_id
        groups jsonb: account_groups
    }
}

resource accounts_api: rest {
    GET "/api/fetch-accounts" as fetch_accounts {
        input {
            client_id: client_id
        }
        response 200 {
            accounts: list[account]
        }
    }
}
```

## Получение групп

Правило очистки опирается на предположение о полноте успешного ответа внешнего сервиса.

```forma
contract fetch_groups {
    http GET "/api/analytics/groups"
    input {
        client_id: client_id from principal
    }

    let accounts = fetch_accounts(:client_id).accounts
    let groups = select groups from analytics_groups where client_id = :client_id
    let closed = :groups.accounts.flatten except :accounts.id

    when :closed is not empty {
        for each group in :groups {
            remove :closed from :group.accounts
        }
        update analytics_groups set groups = :groups where client_id = :client_id
    }

    response 200 {
        body = :groups
    }
}
```

## Обновление групп

```forma
contract update_groups {
    http POST "/api/analytics/groups"
    input {
        client_id: client_id from principal
        body: account_groups
    }

    when invalid input {
        response 400
    }

    update analytics_groups set groups = :body where client_id = :client_id
    response 204
}
```
