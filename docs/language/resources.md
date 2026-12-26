# HTTP APIs and resources

A named `contract` defines an HTTP endpoint, its input, processing steps and final response. A `resource` describes an external dependency.

## REST and HTTP

```forma
resource catalog: rest {
    GET "/products/{id}" as fetch_product {
        input { id: string from path }
        response 200 { name: string }
    }
}

contract product_name {
    http GET "/names/{id}"
    input {
        id: string from path
        locale: string? from query default "en"
    }
    when invalid input { response 400 }
    let result = attempt(fetch_product(:id))
    when or(:result.network_error, not(eq(:result.status, 200))) {
        response 502
    }
    response 200 {
        headers = { language = :locale }
        body = { name = :result.body.name }
    }
}
```

A REST resource declares `GET` or `POST` endpoints. The name after `as` identifies the callable endpoint. Pass references in input order. Use `fetch_product(:id).name` for a successful response or `attempt` to inspect failure conditions.

Input sources are `principal`, `header`, `cookie`, `query`, `path` and `body`. Header and cookie sources take a quoted key. Use `or` for alternatives, as in `token: string from cookie "session" or header "Authorization"`. A `default` must match the field type.

A response contains a status and optional `headers` and `body` expressions. Use `response 204` for an empty response.

## PostgreSQL

```forma
type ClientId = string { length <= 25 }

resource store: postgres {
    table preferences {
        client_id primary key varchar(25): ClientId
        tags jsonb: list[string]
    }
}

contract replace_tags {
    http POST "/tags"
    input {
        client_id: ClientId from principal
        tags: list[string] from body
    }
    update preferences set tags = :tags where client_id = :client_id
    response 204
}
```

A column declares its storage type (`varchar(n)` or `jsonb`) and Forma type. Use the primary key for a single-column lookup or update. For example, `let current = select tags from preferences where client_id = :client_id` reads the stored tags.

The update produces W303 because the contract leaves the missing-row case unspecified. Forma also checks access types and reports potential conflicts between reads and writes. The [account groups example](../../examples/account-groups.form.md) combines a REST lookup with a conditional database update.

[Language reference](README.md) · [Operation transport contracts](transport.md)
