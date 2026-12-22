<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ColorPicker from '#lib/components/app/color-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SquareImageInput from '#lib/components/app/square-image-input.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { DEFAULT_THEME, PALETTES, tones, type Palette } from '#lib/site-theme.js';
	import { cn } from '#lib/utils.js';

	/** I colori delle pagine e l'icona dell'app: valgono per il gestionale e per l'area personale. */
	let { theme }: { theme: Schemas['SiteTheme'] } = $props();
	let error = $state<string | null>(null);
	let accent = $derived(theme.accent);

	const labels: Record<Palette, () => string> = {
		carta: m.theme_palette_carta,
		neutro: m.theme_palette_neutro,
		mare: m.theme_palette_mare,
		salvia: m.theme_palette_salvia,
		lavanda: m.theme_palette_lavanda,
		rosa: m.theme_palette_rosa
	};
	const shades = $derived(tones(accent));
	const changed = $derived(
		theme.palette !== DEFAULT_THEME.palette || theme.accent !== DEFAULT_THEME.accent
	);

	const put = async (palette: Palette, color: string) => {
		await api('/tenant/theme', {
			method: 'PUT',
			body: { palette, accent: color } satisfies Schemas['TenantThemeInput']
		});
		await invalidateAll();
	};
	async function save(palette: Palette, color: string) {
		error = null;
		try {
			await put(palette, color);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let confirmation = $state<Confirmation | null>(null);
	const reset = () =>
		(confirmation = {
			title: m.theme_reset(),
			action: m.confirm_yes(),
			run: () => put(DEFAULT_THEME.palette, DEFAULT_THEME.accent)
		});
	const sendIcon = async (blob: Blob) => {
		await api('/tenant/theme/icon', { method: 'PUT', body: blob });
		await invalidateAll();
	};
	const removeIcon = async () => {
		await api('/tenant/theme/icon', { method: 'DELETE' });
		await invalidateAll();
	};
</script>

<PageSection title={m.theme_title()}>
	{#snippet description()}{m.theme_description()}{/snippet}
	{#snippet action()}
		{#if changed}
			<Button variant="ghost" size="sm" onclick={reset}>{m.theme_reset()}</Button>
		{/if}
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.theme_palette()}</Field.FieldLegend>
		<div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
			{#each PALETTES as p (p)}
				<button
					type="button"
					aria-pressed={theme.palette === p}
					onclick={() => save(p, theme.accent)}
					class={cn(
						'flex min-h-11 items-center gap-2 rounded-lg border bg-card px-3 py-2 text-sm font-medium outline-none hover:bg-muted focus-visible:ring-[3px] focus-visible:ring-ring',
						theme.palette === p && 'border-primary ring-1 ring-primary'
					)}
				>
					<!-- il campione prende i colori della sua tavolozza, non di quella in uso -->
					<span
						data-palette={p}
						class="flex size-7 shrink-0 overflow-hidden rounded-full border"
						aria-hidden="true"
					>
						<span class="flex-1 bg-background"></span><span class="flex-1 bg-sidebar-accent"></span>
					</span>
					{labels[p]()}
				</button>
			{/each}
		</div>
	</Field.FieldSet>
	<Field.Field>
		<Field.FieldLabel for="theme-accent">{m.theme_accent()}</Field.FieldLabel>
		<div class="flex flex-wrap items-center gap-x-6 gap-y-2">
			<ColorPicker id="theme-accent" bind:value={accent} />
			<!-- il tono dei pulsanti nel chiaro e nello scuro: campioni, non comandi -->
			{#each [[m.theme_light(), shades.light], [m.theme_dark(), shades.dark]] as [label, shade] (label)}
				<span class="flex items-center gap-2 text-sm text-muted-foreground">
					<span class="size-5 rounded-full border" style:background={shade} aria-hidden="true"
					></span>
					{label}
				</span>
			{/each}
		</div>
		<Field.FieldDescription>{m.theme_accent_hint()}</Field.FieldDescription>
		{#if accent !== theme.accent}
			<div class="flex gap-2">
				<Button onclick={() => save(theme.palette, accent)}>{m.theme_accent_save()}</Button>
				<Button variant="ghost" onclick={() => (accent = theme.accent)}>{m.cancel()}</Button>
			</div>
		{/if}
	</Field.Field>
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.theme_icon()}</Field.FieldLegend>
		<Field.FieldDescription>{m.theme_icon_hint()}</Field.FieldDescription>
		<div class="flex flex-wrap items-center gap-3">
			<img
				src="/api/site/icon?v={theme.icon ?? theme.accent.slice(1)}"
				alt=""
				class="size-16 rounded-2xl border"
			/>
			<SquareImageInput
				icon
				hasImage={!!theme.icon}
				label={m.theme_icon_choose()}
				removeLabel={m.theme_icon_remove()}
				onchange={sendIcon}
				onremove={removeIcon}
			/>
		</div>
	</Field.FieldSet>
</PageSection>

<ConfirmDialog bind:confirmation />
