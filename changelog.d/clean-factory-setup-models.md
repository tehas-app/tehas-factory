### Changes

- `tehas setup` says why a model endpoint gave no list: curl could not be started, the endpoint refused the request and with which status, it could not be reached, it gave no answer in 30 s, or it answered with no models. At 401 and 403 it says to check the key, at 404 to check the address.
- `tehas setup` shows an endpoint without the name and password in its address, and refuses a model key with a control character in it, such as a line end.
