//! The ports' fake as GitHub guards it: each handle is opened for the token
//! the call brings. A call with none is refused, and so is a write that the
//! permissions of the token's row do not hold. The fake itself answers a call
//! whatever it carries, so a run that lost its token went unseen on it.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::words::Keys;
use tehas_ports::*;

struct Strict {
    site: Arc<dyn Site>,
    desk: Desk,
}

/// `site` behind its guard, served in a directory of its own, with the
/// credential port of a direct road's host for the project `repo` whose
/// id is `id`.
pub fn served(site: Arc<dyn Site>, repo: &str, id: ProjectId) -> std::io::Result<Served> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("st-{}-{n}", std::process::id()));
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700).create(&dir)?;
    let desk = Arc::new(AppDesk {
        repo: repo.to_string(),
        id,
    });
    Served::start_crediting(
        &dir,
        move |desk| {
            Arc::new(Strict {
                site: site.clone(),
                desk: desk.clone(),
            })
        },
        desk,
    )
}

/// The credential port as the adapter host's desk answers it on the
/// direct road (console/adapter/src/host.rs, `CredentialDesk`): a mint
/// of the host's own token, for the host's own project, signed by the
/// caller's App. The desk asks the caller's holder for the App's
/// assertion over the call's own connection, and the code host trades
/// it for the App's token, `ghs_app` here as GitHub's fake answers it.
/// A caller with no App sends nothing. Every other call ends as the
/// laws' host ends it: no program of this world asks one.
struct AppDesk {
    repo: String,
    id: ProjectId,
}

impl tehas_adapter_api::credential::CredentialHost for AppDesk {
    fn credential(
        &self,
        _socket: tehas_adapter_api::sockets::Socket,
        method: tehas_adapter_api::credential::Method,
        args: &tehas_adapter_api::credential::Args,
        for_project: Option<&str>,
        _at: Option<At>,
        desk: &Desk,
    ) -> Result<tehas_adapter_api::frame::Item, Outcome> {
        let full = matches!(method, tehas_adapter_api::credential::Method::Mint)
            && args.scope == Some(Scope::Full);
        if !full {
            return Err(Outcome::Forbidden);
        }
        if for_project.is_some() {
            return Err(Outcome::Refused(Refusal::Invalid));
        }
        let by = Instant::now() + Duration::from_secs(30);
        if desk.clone().app(by).is_none() {
            return Err(Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            });
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let minted = Minted::new(
            Token::new(Secret::new("ghs_app"), At::new(now + 3600)),
            Scope::Full,
            ProjectName::new(&self.repo),
            self.id.clone(),
        );
        tehas_adapter_api::credential::end_mint(&minted)
            .ok_or(Outcome::Unread(Unread::Inconsistent))
    }
}

impl Strict {
    /// The scope of the token the call in flight brings, by the tokens
    /// `app_world` keeps.
    fn scope(&self) -> Got<Scope> {
        let by = Instant::now() + Duration::from_secs(30);
        let token = self.desk.clone().factory("", by);
        match token.as_ref().map(|t| t.secret.expose()) {
            Some("ghs_app") => Ok(Scope::Full),
            Some("ghs_cycle" | "ghs_session") => Ok(Scope::Session),
            _ => Err(Outcome::SignedOut),
        }
    }

    fn may_write(&self, what: &str) -> Got<()> {
        let held = tehas_adapter_api::stamp::permissions(self.scope()?, false);
        held.contains(&(what, "write"))
            .then_some(())
            .ok_or(Outcome::Forbidden)
    }
}

impl Site for Strict {
    fn realms(&self) -> &[Realm] {
        self.site.realms()
    }
    fn tickets(&self, by: &Actor, c: Caller) -> Got<Box<dyn Tickets + Send>> {
        self.scope()?;
        self.site.tickets(by, c)
    }
    fn ticket_writes(&self, by: &Actor, c: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        self.may_write("issues")?;
        self.site.ticket_writes(by, c)
    }
    fn blueprints(&self, by: &Actor, c: Caller) -> Got<Box<dyn Blueprints + Send>> {
        self.scope()?;
        self.site.blueprints(by, c)
    }
    fn blueprint_writes(&self, by: &Actor, c: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        self.may_write("issues")?;
        self.site.blueprint_writes(by, c)
    }
    fn code_host(&self, by: &Actor, c: Caller) -> Got<Box<dyn CodeHost + Send>> {
        self.scope()?;
        self.site.code_host(by, c)
    }
    fn code_host_writes(&self, by: &Actor, c: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        self.may_write("pull_requests")?;
        self.site.code_host_writes(by, c)
    }
    fn identity(&self, by: &Actor, c: Caller) -> Got<Box<dyn Identity + Send>> {
        self.scope()?;
        self.site.identity(by, c)
    }
    fn board(&self, by: &Actor, c: Caller) -> Got<Box<dyn Board + Send>> {
        self.scope()?;
        self.site.board(by, c)
    }
    fn meter(&self) -> Vec<MeterRow> {
        self.site.meter()
    }
    fn mark_name(&self, mark: &Mark) -> String {
        self.site.mark_name(mark)
    }
    fn marker_text(&self, marker: &Marker) -> String {
        self.site.marker_text(marker)
    }
    fn read_names(&self, text: &str) -> Got<Vec<Named>> {
        self.site.read_names(text)
    }
    fn project_of(&self, remote: &GitRemote) -> Option<ProjectName> {
        self.site.project_of(remote)
    }
    fn read_page(&self, page: &SitePage) -> Got<Option<WebLink>> {
        self.site.read_page(page)
    }
    fn holds_marker(&self, text: &str) -> bool {
        self.site.holds_marker(text)
    }
    fn commit_email(&self, who: &Account) -> Option<String> {
        self.site.commit_email(who)
    }
    fn until(&self, until: At) -> Arc<dyn Site> {
        Arc::new(Strict {
            site: self.site.until(until),
            desk: self.desk.clone(),
        })
    }
}
