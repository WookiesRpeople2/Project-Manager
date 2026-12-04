//! Storage for the OAuth authorization server that guards the MCP endpoint. Secrets
//! (client secrets, codes, tokens) are stored only as SHA-256 hashes.

use chrono::{DateTime, Utc};
use sea_orm::{
    sea_query::{Expr, ExprTrait, Query},
    ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, TransactionTrait,
};
use uuid::Uuid;

use crate::http::{
    entities::{
        oauth_authorization_codes as codes, oauth_clients as clients, oauth_grants as grants,
    },
    error::AppResult,
    models::ConnectedApp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: String,
    pub secret_hash: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct AuthorizationCode {
    pub code_hash: String,
    pub client_id: String,
    pub user_id: Uuid,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub scope: String,
    pub resource: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct Grant {
    pub id: Uuid,
    pub client_id: String,
    pub user_id: Uuid,
    pub scope: String,
    pub resource: String,
    pub access_token_hash: String,
    pub access_expires_at: DateTime<Utc>,
    pub refresh_token_hash: String,
    pub refresh_expires_at: DateTime<Utc>,
    /// The refresh token this grant's current one replaced, kept to detect replays.
    pub previous_refresh_token_hash: Option<String>,
    pub created_at: DateTime<Utc>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// The outcome of presenting an authorization code at the token endpoint.
#[derive(Debug, Clone)]
pub enum CodeClaim {
    /// First redemption: the code is now marked used and tied to the grant about to be issued.
    Claimed(AuthorizationCode),
    /// The code was redeemed before.
    Reused,
    Unknown,
}

/// What `delete_stale` removes.
#[derive(Debug, Clone, Copy)]
pub struct CleanupCutoffs {
    /// Grants whose refresh token expired before this are removed.
    pub grants_expired_before: DateTime<Utc>,
    /// Codes that expired before this are removed once no grant issued from them is left.
    pub codes_expired_before: DateTime<Utc>,
    /// Clients registered before this that never completed a flow are removed.
    pub clients_registered_before: DateTime<Utc>,
}

/// What the OAuth service needs from storage. The database implements it; tests use
/// [`MemoryOAuthRepository`](super::testing::MemoryOAuthRepository).
#[async_trait::async_trait]
pub trait OAuthRepository: Send + Sync {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>>;
    /// Registers a client identified by its metadata document, unless it already is.
    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()>;
    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()>;
    /// Marks the code used and records `grant_id` as the grant it issues, unless it was
    /// already used. Used codes are kept so a second redemption can revoke that grant.
    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim>;
    /// Stores the grant issued from a claimed code and marks its client as having completed a
    /// flow. Returns false, storing nothing, when the code was revoked by a replay meanwhile.
    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool>;
    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>>;
    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>>;
    /// Replaces the grant's tokens (and its previous refresh token hash) only while
    /// `previous_refresh_hash` is still current, so two concurrent refreshes with the same
    /// token cannot both succeed. The service treats the loser as a replay and revokes the grant.
    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool>;
    /// Revokes the grant whose previous refresh token is this one; returns whether one existed.
    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool>;
    /// Revokes a replayed code and the grant issued from it; returns whether a grant existed.
    /// Serialized with `insert_grant` on the code's row, so a grant still being issued is
    /// either deleted here or never stored.
    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool>;
    /// Revokes the client's grant whose current access or refresh token has this hash.
    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool>;
    /// The user's grants whose refresh token is still valid at `now`, newest first.
    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>>;
    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool>;
    /// Deletes expired grants, expired codes whose grant is gone, and abandoned clients.
    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()>;
}

impl From<clients::Model> for OAuthClient {
    fn from(row: clients::Model) -> Self {
        Self {
            id: row.id,
            name: row.name,
            redirect_uris: row.redirect_uris,
            auth_method: row.auth_method,
            secret_hash: row.secret_hash,
            created_at: row.created_at,
        }
    }
}

impl From<codes::Model> for AuthorizationCode {
    fn from(row: codes::Model) -> Self {
        Self {
            code_hash: row.code_hash,
            client_id: row.client_id,
            user_id: row.user_id,
            redirect_uri: row.redirect_uri,
            code_challenge: row.code_challenge,
            scope: row.scope,
            resource: row.resource,
            expires_at: row.expires_at,
        }
    }
}

impl From<grants::Model> for Grant {
    fn from(row: grants::Model) -> Self {
        Self {
            id: row.id,
            client_id: row.client_id,
            user_id: row.user_id,
            scope: row.scope,
            resource: row.resource,
            access_token_hash: row.access_token_hash,
            access_expires_at: row.access_expires_at,
            refresh_token_hash: row.refresh_token_hash,
            refresh_expires_at: row.refresh_expires_at,
            previous_refresh_token_hash: row.previous_refresh_token_hash,
            created_at: row.created_at,
            refreshed_at: row.refreshed_at,
        }
    }
}

fn client_row(client: &OAuthClient) -> clients::ActiveModel {
    clients::ActiveModel {
        id: Set(client.id.clone()),
        name: Set(client.name.clone()),
        redirect_uris: Set(client.redirect_uris.clone()),
        auth_method: Set(client.auth_method.clone()),
        secret_hash: Set(client.secret_hash.clone()),
        created_at: Set(client.created_at),
        ..Default::default()
    }
}

#[async_trait::async_trait]
impl OAuthRepository for DatabaseConnection {
    async fn insert_client(&self, client: &OAuthClient) -> AppResult<()> {
        clients::Entity::insert(client_row(client))
            .exec_without_returning(self)
            .await?;
        Ok(())
    }

    async fn client(&self, id: &str) -> AppResult<Option<OAuthClient>> {
        Ok(clients::Entity::find_by_id(id)
            .one(self)
            .await?
            .map(OAuthClient::from))
    }

    async fn ensure_metadata_client(&self, client: &OAuthClient) -> AppResult<()> {
        let mut row = client_row(client);
        row.secret_hash = sea_orm::NotSet;
        clients::Entity::insert(row)
            .on_conflict_do_nothing()
            .exec_without_returning(self)
            .await?;
        Ok(())
    }

    async fn insert_code(&self, code: &AuthorizationCode) -> AppResult<()> {
        codes::Entity::insert(codes::ActiveModel {
            code_hash: Set(code.code_hash.clone()),
            client_id: Set(code.client_id.clone()),
            user_id: Set(code.user_id),
            redirect_uri: Set(code.redirect_uri.clone()),
            code_challenge: Set(code.code_challenge.clone()),
            scope: Set(code.scope.clone()),
            resource: Set(code.resource.clone()),
            expires_at: Set(code.expires_at),
            ..Default::default()
        })
        .exec_without_returning(self)
        .await?;
        Ok(())
    }

    async fn claim_code(&self, code_hash: &str, grant_id: Uuid) -> AppResult<CodeClaim> {
        let claimed = codes::Entity::update_many()
            .col_expr(codes::Column::UsedAt, Expr::current_timestamp())
            .col_expr(codes::Column::GrantId, Expr::value(grant_id))
            .filter(codes::Column::CodeHash.eq(code_hash))
            .filter(codes::Column::UsedAt.is_null())
            .exec_with_returning(self)
            .await?;
        if let Some(code) = claimed.into_iter().next() {
            return Ok(CodeClaim::Claimed(code.into()));
        }
        let known = codes::Entity::find_by_id(code_hash).one(self).await?;
        Ok(match known {
            Some(_) => CodeClaim::Reused,
            None => CodeClaim::Unknown,
        })
    }

    async fn insert_grant(&self, grant: &Grant, code_hash: &str) -> AppResult<bool> {
        let tx = self.begin().await?;
        let code = codes::Entity::find_by_id(code_hash)
            .lock_exclusive()
            .one(&tx)
            .await?;
        if !code.is_some_and(|code| code.revoked_at.is_none()) {
            return Ok(false);
        }
        grants::ActiveModel {
            id: Set(grant.id),
            client_id: Set(grant.client_id.clone()),
            user_id: Set(grant.user_id),
            scope: Set(grant.scope.clone()),
            resource: Set(grant.resource.clone()),
            access_token_hash: Set(grant.access_token_hash.clone()),
            access_expires_at: Set(grant.access_expires_at),
            refresh_token_hash: Set(grant.refresh_token_hash.clone()),
            refresh_expires_at: Set(grant.refresh_expires_at),
            created_at: Set(grant.created_at),
            ..Default::default()
        }
        .insert(&tx)
        .await?;
        clients::Entity::update_many()
            .col_expr(clients::Column::AuthorizedAt, Expr::value(grant.created_at))
            .filter(clients::Column::Id.eq(&grant.client_id))
            .filter(clients::Column::AuthorizedAt.is_null())
            .exec(&tx)
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn grant_by_access_token(&self, access_token_hash: &str) -> AppResult<Option<Grant>> {
        Ok(grants::Entity::find()
            .filter(grants::Column::AccessTokenHash.eq(access_token_hash))
            .one(self)
            .await?
            .map(Grant::from))
    }

    async fn grant_by_refresh_token(&self, refresh_token_hash: &str) -> AppResult<Option<Grant>> {
        Ok(grants::Entity::find()
            .filter(grants::Column::RefreshTokenHash.eq(refresh_token_hash))
            .one(self)
            .await?
            .map(Grant::from))
    }

    async fn rotate_grant(&self, previous_refresh_hash: &str, grant: &Grant) -> AppResult<bool> {
        let rotated = grants::Entity::update_many()
            .set(grants::ActiveModel {
                access_token_hash: Set(grant.access_token_hash.clone()),
                access_expires_at: Set(grant.access_expires_at),
                refresh_token_hash: Set(grant.refresh_token_hash.clone()),
                refresh_expires_at: Set(grant.refresh_expires_at),
                previous_refresh_token_hash: Set(grant.previous_refresh_token_hash.clone()),
                refreshed_at: Set(grant.refreshed_at),
                ..Default::default()
            })
            .filter(grants::Column::Id.eq(grant.id))
            .filter(grants::Column::RefreshTokenHash.eq(previous_refresh_hash))
            .exec(self)
            .await?;
        Ok(rotated.rows_affected == 1)
    }

    async fn delete_grant_by_previous_refresh_token(
        &self,
        refresh_token_hash: &str,
    ) -> AppResult<bool> {
        let deleted = grants::Entity::delete_many()
            .filter(grants::Column::PreviousRefreshTokenHash.eq(refresh_token_hash))
            .exec(self)
            .await?;
        Ok(deleted.rows_affected > 0)
    }

    async fn revoke_code(&self, code_hash: &str) -> AppResult<bool> {
        let tx = self.begin().await?;
        let revoked = codes::Entity::update_many()
            .col_expr(
                codes::Column::RevokedAt,
                Expr::cust("COALESCE(revoked_at, NOW())"),
            )
            .filter(codes::Column::CodeHash.eq(code_hash))
            .exec_with_returning(&tx)
            .await?;
        let Some(grant_id) = revoked.into_iter().next().and_then(|code| code.grant_id) else {
            tx.commit().await?;
            return Ok(false);
        };
        let deleted = grants::Entity::delete_by_id(grant_id).exec(&tx).await?;
        tx.commit().await?;
        Ok(deleted.rows_affected > 0)
    }

    async fn delete_client_grant_by_token(
        &self,
        client_id: &str,
        token_hash: &str,
    ) -> AppResult<bool> {
        let deleted = grants::Entity::delete_many()
            .filter(grants::Column::ClientId.eq(client_id))
            .filter(
                Condition::any()
                    .add(grants::Column::AccessTokenHash.eq(token_hash))
                    .add(grants::Column::RefreshTokenHash.eq(token_hash)),
            )
            .exec(self)
            .await?;
        Ok(deleted.rows_affected > 0)
    }

    async fn connected_apps(
        &self,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<ConnectedApp>> {
        Ok(grants::Entity::find()
            .select_only()
            .column(grants::Column::Id)
            .column_as(clients::Column::Name, "client_name")
            .column_as(grants::Column::CreatedAt, "connected_at")
            .column_as(grants::Column::RefreshedAt, "last_refreshed_at")
            .inner_join(clients::Entity)
            .filter(grants::Column::UserId.eq(user_id))
            .filter(grants::Column::RefreshExpiresAt.gt(now))
            .order_by_desc(grants::Column::CreatedAt)
            .into_model::<ConnectedApp>()
            .all(self)
            .await?)
    }

    async fn delete_user_grant(&self, user_id: Uuid, id: Uuid) -> AppResult<bool> {
        let deleted = grants::Entity::delete_many()
            .filter(grants::Column::Id.eq(id))
            .filter(grants::Column::UserId.eq(user_id))
            .exec(self)
            .await?;
        Ok(deleted.rows_affected > 0)
    }

    async fn delete_stale(&self, cutoffs: CleanupCutoffs) -> AppResult<()> {
        let tx = self.begin().await?;
        grants::Entity::delete_many()
            .filter(grants::Column::RefreshExpiresAt.lte(cutoffs.grants_expired_before))
            .exec(&tx)
            .await?;
        codes::Entity::delete_many()
            .filter(codes::Column::ExpiresAt.lte(cutoffs.codes_expired_before))
            .filter(
                Expr::exists(
                    Query::select()
                        .expr(Expr::val(1))
                        .from(grants::Entity)
                        .and_where(
                            Expr::col((grants::Entity, grants::Column::Id))
                                .equals((codes::Entity, codes::Column::GrantId)),
                        )
                        .to_owned(),
                )
                .not(),
            )
            .exec(&tx)
            .await?;
        clients::Entity::delete_many()
            .filter(clients::Column::AuthorizedAt.is_null())
            .filter(clients::Column::CreatedAt.lte(cutoffs.clients_registered_before))
            .exec(&tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}
