### Changes

- `tehas setup` says why a model endpoint gave no list: curl could not be started, curl cannot read the address, the host is not known, no connection could be made, no answer came in 30 s, the endpoint could not be reached for another reason such as its certificate, the endpoint refused the request and with which status, it answered with something that is no list, or it answered with no models. It says to check the key at 401 and 403, and to check the address at 404 and for an answer that is no list. For an address curl cannot read it says to check the name and password in it too.
- `tehas setup` shows an endpoint without the name and password in its address, and refuses a model key with a control character in it, such as a line end.
- An address of a model endpoint may have brackets and braces in it.
