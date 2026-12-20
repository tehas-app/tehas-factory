### Changes

- Behind an upstream, a call for a token, for the facts of the App or for a sign-in now reads forbidden when the App is not installed on the project or may not do what is asked, as other calls already do. It used to read as a site that could not be reached. `tehasbot adapter-token --cycle` says which of the two it is and what to do. Any other fault still reads as unreachable (#5495).
