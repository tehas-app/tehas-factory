### Changes

- A read that would ask GitHub for more than 100 items a page is refused before it is sent, and the adapter's log line names the limit and the size asked. GitHub refuses such a query whole, which froze the queue on the 2.1 line (tehas-app/tehas-factory#5664).
