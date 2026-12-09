CREATE TABLE quota_usage (
 date date NOT NULL,provider text NOT NULL CHECK(provider='coingecko'),
 attempts integer NOT NULL DEFAULT 0,successes integer NOT NULL DEFAULT 0,
 estimated_credits integer NOT NULL DEFAULT 0,updated_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(date,provider)
);
CREATE TABLE quota_attempts (
 id uuid PRIMARY KEY,provider text NOT NULL CHECK(provider='coingecko'),
 attempted_at timestamptz NOT NULL,kind text NOT NULL,
 status integer,settled_at timestamptz
);
CREATE INDEX quota_attempts_recent ON quota_attempts(provider,attempted_at);
CREATE TABLE provider_cooldowns (
 provider text PRIMARY KEY CHECK(provider='coingecko'),not_before timestamptz NOT NULL
);
