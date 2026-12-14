### Changes

- Three fuzz targets cover the adapter's request path: the URL and path
  builder, the request and answer header filters, and the origin and host
  name rules of the grants. Their fixed corpora run as ordinary tests of
  the gate, so a parser on that path that starts accepting what the spec
  refuses fails the gate without a campaign (#3352).
