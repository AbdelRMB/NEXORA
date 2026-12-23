-- +migrate Up
-- The notification centre shows the details of a notification too, as a
-- message key and its parameters, like its title.
ALTER TABLE notifications ADD COLUMN description_key TEXT NOT NULL DEFAULT '';
ALTER TABLE notifications ADD COLUMN description_params_json TEXT NOT NULL DEFAULT '{}';

-- +migrate Down
ALTER TABLE notifications DROP COLUMN description_params_json;
ALTER TABLE notifications DROP COLUMN description_key;
