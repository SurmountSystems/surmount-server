CREATE SCHEMA IF NOT EXISTS heartwood;

CREATE TABLE IF NOT EXISTS heartwood.search_documents (
  rid TEXT NOT NULL,
  visibility TEXT NOT NULL CHECK (visibility IN ('public', 'private')),
  kind TEXT NOT NULL CHECK (kind IN ('repository', 'issue', 'patch', 'readme')),
  title TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  tsv tsvector GENERATED ALWAYS AS (
    setweight(to_tsvector('english', coalesce(title, '')), 'A')
    || setweight(to_tsvector('english', coalesce(body, '')), 'B')
  ) STORED
);

CREATE INDEX IF NOT EXISTS search_documents_tsv_gin
  ON heartwood.search_documents USING GIN (tsv);

CREATE INDEX IF NOT EXISTS search_documents_visibility_rid
  ON heartwood.search_documents (visibility, rid);
