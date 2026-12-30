### Adopter action

- For a factory whose product is tehas-factory, tehas-industry or tehas-interface: add the model `mistral-5-nano` to the instance's `models.json` before the update. The session model that these three name in `.pi/settings.json` was `qwen3.8-flash-next`, an alias of the same model. `install.sh` stops with "nothing was installed" where the list lacks it. It worked when `install.sh --check` says nothing of the session model.
