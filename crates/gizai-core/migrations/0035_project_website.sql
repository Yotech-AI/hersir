-- HT-155: a project's website (`gizai_core::site`). These stay on this computer: sharing-schema.json has them on the
-- projects' local list. No column is dropped (A8).
-- * website_url: its address, http:// or https:// with a host; NULL: none.
-- * site_json: what its page's <head> said when it was last read, as JSON (`site::ProjectSite`: title, description,
--   siteName, imageUrl, fetchedAt, error); NULL: never read (no website, or its read hasn't ended yet).
-- * site_icon: its icon as a data URL "data:image/png;base64,…", a PNG of 64 × 64 of at most 16 KB; NULL: none, the
--   project shows its colour dot.
ALTER TABLE projects ADD COLUMN website_url TEXT;
ALTER TABLE projects ADD COLUMN site_json TEXT;
ALTER TABLE projects ADD COLUMN site_icon TEXT;
