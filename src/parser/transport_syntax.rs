use super::*;

impl Syntax<'_> {
    fn key_path(&mut self) -> Parsed<Ref> {
        Ok(Ref {
            root: self.id()?,
            path: self.path()?,
        })
    }

    pub(super) fn transport(&mut self) -> Parsed<WireSpec> {
        self.open()?;
        let protocol = match self.want("http|grpc|kafka")?.s() {
            "http" => {
                let verb = self.want("GET|POST")?;
                let path = self.string()?;
                self.lines();
                let input = if self.eat("input") {
                    Some(self.items(|p| p.field("input"))?)
                } else {
                    None
                };
                self.lines();
                self.want("response")?;
                let status = self.int()?;
                Protocol::Http {
                    verb,
                    path,
                    status,
                    input,
                }
            }
            "grpc" => Protocol::Grpc(self.string()?),
            _ => {
                let bus = self.id()?;
                self.lines();
                self.want("request")?;
                let request = self.string()?;
                self.want("key")?;
                let key = self.key_path()?;
                self.lines();
                self.want("response")?;
                let response = self.string()?;
                self.want("key")?;
                self.want("header")?;
                let response_key = self.string()?;
                self.lines();
                self.want("correlate")?;
                let correlation = self.key_path()?;
                self.want("with")?;
                self.want("header")?;
                let header = self.string()?;
                self.lines();
                self.want("delivery")?;
                let delivery = self.want("at_least_once|at_most_once|exactly_once")?;
                Protocol::Kafka(Box::new(Exchange {
                    bus,
                    request,
                    key,
                    response,
                    response_key,
                    correlation,
                    header,
                    delivery,
                }))
            }
        };
        self.lines();
        let idempotent = if self.eat("idempotent") {
            self.want("by")?;
            Some(self.key_path()?)
        } else {
            None
        };
        self.close()?;
        Ok(WireSpec {
            protocol,
            idempotent,
        })
    }
}
