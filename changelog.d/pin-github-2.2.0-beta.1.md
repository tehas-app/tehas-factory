### Changes

- The release runs the GitHub plugin v2.2.0-beta.1, the first beta of the plugin for tehas 2.4. It can ask GitHub for the open issues that carry one of the factory's labels, so a project with many open issues can be read. Two stored read queries are new for it. They read the same fields of the same repository as the queries they are made from, only for issues that carry one of at most twenty labels. No new permission, host or write.

### Adopter action

- Behind an industry, stay on the version you run now until a release of tehas-industry names this one. Upgrade the industry first, then the factory. With an industry that does not know the two new queries, the poll reads every open issue as before, with the limit of about 300, and says to update industry. A factory without an industry is not concerned.
