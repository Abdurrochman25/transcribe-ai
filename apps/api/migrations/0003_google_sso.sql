-- 0003 — SSO Google: akun tanpa password + identitas Google.
-- password_hash jadi nullable (akun google-only), google_sub unik saat terisi.
ALTER TABLE users ALTER COLUMN password_hash DROP NOT NULL;
ALTER TABLE users ADD COLUMN google_sub text UNIQUE;
