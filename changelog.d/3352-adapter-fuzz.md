### Changes

- Three fuzz targets cover the adapter's request path: the URL and path
  builder, the request and answer header filters, and the origin and host
  name rules of the grants. Their fixed corpora run as ordinary tests of
  the gate, so a parser on that path that starts accepting what the spec
  refuses fails the gate without a campaign (#3352).
- Two more fuzz targets cover the adapter's GraphQL side: the persisted
  operation reader and the adapter's own body reader, and the search rule
  that holds every search to the instance's repository. Their fixed
  corpora run as ordinary tests of the gate, as the three before them do
  (#3352).
