use super::*;
pub(super) type Facts = Map<String, (Set<String>, Token)>;
pub(super) fn restrict(
    d: &mut Document,
    facts: &mut Facts,
    f: &Token,
    op: &Token,
    values: &[Token],
) {
    if values.is_empty() {
        return;
    }
    let new: Set<_> = values.iter().map(Token::canonical).collect();
    let allowed = if let Some((prior, at)) = facts.get(f.s()) {
        let allowed = if op.s() == "!=" {
            prior - &new
        } else {
            prior & &new
        };
        if allowed.is_empty() {
            d.report(
                "W211",
                &values[0],
                "Предыдущий фильтр исключает все варианты",
                Some(at),
            )
        } else if op.s() != "!=" {
            for v in values {
                if !allowed.contains(&v.canonical()) {
                    d.report(
                        "W210",
                        v,
                        format!("Значение {v} исключено предыдущим фильтром"),
                        Some(at),
                    )
                }
            }
        }
        if &allowed == prior {
            return;
        }
        allowed
    } else if op.s() == "!=" {
        return;
    } else {
        new
    };
    facts.insert(f.text.clone(), (allowed, f.clone()));
}
#[derive(Default)]
pub(super) struct Writes {
    visited: Set<(Token, String)>,
    reads: Set<(Token, String)>,
    writers: Map<String, Vec<(Token, Token, bool)>>,
}
impl Writes {
    pub(super) fn access(
        &mut self,
        d: &mut Document,
        scope: &Scope,
        a: &Access,
        update: Option<&Token>,
    ) {
        let Some(c) = scope.contract else { return };
        let key = format!("{}.{}", a.table, a.column);
        if self.visited.insert((c.name.clone(), a.table.text.clone())) {
            d.report(
                "W303",
                &a.table,
                format!("Не описано отсутствие строки в {} для {}", a.table, c.name),
                None,
            )
        }
        let Some(t) = update else {
            self.reads.insert((c.name.clone(), key));
            return;
        };
        d.index.conditions.insert(t.clone(), scope.guards.clone());
        if matches!(&c.kind,Contract(v,..) if v.s()=="GET")
            || matches!(&c.kind,Implement(t,_) if d.index.transports.get(&t.to_string()).is_some_and(|b|b.protocol=="HTTP" && b.route.starts_with("GET ")))
        {
            let condition = if scope.guards.is_empty() {
                "без условия".into()
            } else {
                scope
                    .guards
                    .iter()
                    .map(|r| format!("{r} не пуст"))
                    .collect::<Vec<_>>()
                    .join(" и ")
            };
            d.report(
                "W301",
                t,
                format!("GET записывает {key} ({condition})"),
                None,
            )
        }
        let read = self.reads.contains(&(c.name.clone(), key.clone()));
        let prev = self.writers.entry(key.clone()).or_default();
        for (name, at, was_read) in prev.iter() {
            if name != &c.name && (read || *was_read) {
                d.report(
                    "W302",
                    t,
                    format!(
                        "Возможна потеря изменения {key} при параллельной записи {name} и {}",
                        c.name
                    ),
                    Some(at),
                )
            }
        }
        prev.push((c.name.clone(), t.clone(), read))
    }
}
