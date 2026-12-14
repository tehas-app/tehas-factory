### Changes

- The release gate now fetches the adapter component that the release pin
  names and holds it to the adapter's world, the same comparison the pack
  itself makes, on every gated commit, proofs or no proofs. A cut that
  pins a component which is not of the world now fails the gate itself,
  instead of failing later, after the whole gate has passed, in the pack.
