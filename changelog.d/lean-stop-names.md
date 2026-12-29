### Changes

- A lean cycle that is handed back is reported with the step it stopped in, such as `ci` or `direct`, where the report said `handback`. When its own check was red the report gives the cause `ci:full`. So stops in different steps have a different `sig` in the marker of the park comment, and are not taken for the same park any more; two stops on a red check still have the same one. `factory_park` gives the same step and `sig`. The first such stop after this update is not said to repeat the one before it.
