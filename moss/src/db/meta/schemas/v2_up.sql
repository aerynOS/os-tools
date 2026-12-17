-- SPDX-FileCopyrightText: 2026 aerynOS Developers
-- SPDX-License-Identifier: MPL-2.0

CREATE INDEX IF NOT EXISTS meta_name ON meta (name);
CREATE INDEX IF NOT EXISTS meta_providers_provider ON meta_providers (provider);
