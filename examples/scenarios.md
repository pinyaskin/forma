# Account group behavior

The [account groups contract](account-groups.form.md) preserves the order of stored IDs that appear in a complete, successful account lookup.

| Stored IDs | Available IDs | Result | GET writes |
| --- | --- | --- | --- |
| [125, 123, 124] | [124, 125] | [125, 124] | 1 |
| [125, 123, 124] | [124, 123, 125] | [125, 123, 124] | 0 |
| [125, 123, 124] | [] | [] | 1 |

For an existing client, POST rejects string IDs with status 400. A list of integer IDs may contain duplicates. A successful update returns 204.
