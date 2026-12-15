package app

import (
	"context"
	"log/slog"

	"github.com/AbdelRMB/NEXORA/internal/app/dto"
	"github.com/AbdelRMB/NEXORA/internal/core"
	"github.com/AbdelRMB/NEXORA/internal/settings"
)

// maxSettingsBatch bounds the number of settings changed in one call.
const maxSettingsBatch = 64

// SettingsService reads and changes the application settings.
type SettingsService struct {
	registry *settings.Registry
	logger   *slog.Logger
}

// NewSettingsService returns a ready-to-bind SettingsService.
func NewSettingsService(registry *settings.Registry, logger *slog.Logger) *SettingsService {
	return &SettingsService{registry: registry, logger: core.ModuleLogger(logger, "settings")}
}

// GetAll returns the current value of every setting, keyed by setting key.
func (s *SettingsService) GetAll() map[string]any {
	return s.registry.All()
}

// Set validates and stores several settings at once: either all of them are
// applied or none is. Unknown keys and invalid values return
// INVALID_ARGUMENT with the offending key in params.field.
func (s *SettingsService) Set(ctx context.Context, values map[string]any) error {
	return invokeErr(ctx, s.logger, "SettingsService.Set", func(ctx context.Context) error {
		if len(values) == 0 || len(values) > maxSettingsBatch {
			return core.E(core.CodeInvalidArgument, nil, "field", "values")
		}
		return s.registry.Set(ctx, values)
	})
}

// Reset restores the default value of the given keys, or of every setting
// when keys is empty.
func (s *SettingsService) Reset(ctx context.Context, keys []string) error {
	return invokeErr(ctx, s.logger, "SettingsService.Reset", func(ctx context.Context) error {
		if len(keys) > maxSettingsBatch {
			return core.E(core.CodeInvalidArgument, nil, "field", "keys")
		}
		return s.registry.Reset(ctx, keys)
	})
}

// Schema describes every setting.
func (s *SettingsService) Schema() []dto.SettingDefinition {
	defs := s.registry.Schema()
	out := make([]dto.SettingDefinition, len(defs))
	for i, d := range defs {
		out[i] = dto.SettingDefinition{
			Key: d.Key, Kind: string(d.Kind), Default: d.Default, Options: d.Options,
			Min: d.Min, Max: d.Max, Category: d.Category, Hidden: d.Hidden, RequiresRestart: d.RequiresRestart,
		}
	}
	return out
}
