<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ColorPicker from '#lib/components/app/color-picker.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import WalletIssuerDialog from './wallet-issuer-dialog.svelte';
	import WalletPreview from './wallet-preview.svelte';
	import { fieldLabels, fields } from './wallet-fields.js';

	/** L'editor della tessera in Google Wallet dell'entità: aspetto, immagine grande ed emittente. */
	let {
		entity,
		pass,
		branding
	}: {
		entity: string;
		pass: Schemas['WalletPass'];
		branding: Schemas['Branding'] | undefined;
	} = $props();

	const MAX_ROWS = 3;
	const MAX_ITEMS = 3;

	const fromServer = () => structuredClone($state.snapshot(pass.design));
	let design = $state<Schemas['Design']>(fromServer());
	let ownColor = $state(!!fromServer().background);
	let hero = $state<{ file: File | null; remove: boolean; local: string | null }>({
		file: null,
		remove: false,
		local: null
	});
	let saving = $state(false);
	let failed = $state<string | null>(null);
	let confirmation = $state<Confirmation | null>(null);
	let issuerDialog: WalletIssuerDialog;

	// cambiata entità o salvato: si riparte da quello che dice il server
	$effect(() => {
		const fresh = fromServer();
		design = fresh;
		ownColor = !!fresh.background;
		hero = { file: null, remove: false, local: null };
	});

	const entityColor = $derived(branding?.primary_color ?? '#1f1d1a');
	const color = $derived(ownColor && design.background ? design.background : entityColor);
	const heroUrl = $derived(
		hero.remove ? null : (hero.local ?? (pass.hero ? `/api/site/wallet-images/${pass.hero}` : null))
	);
	const fieldItems = fields.map((f) => ({ value: f, label: fieldLabels[f]() }));
	const barcodeItems = [{ value: '', label: m.wallet_barcode_none() }, ...fieldItems];
	const used = $derived(new Set(design.rows.flat().map((i) => i.field)));
	const unused = $derived(fields.filter((f) => !used.has(f)));

	function addRow() {
		design.rows.push([{ field: unused[0], label: null }]);
	}
	function addItem(row: Schemas['WalletItem'][]) {
		row.push({ field: unused[0], label: null });
	}
	function removeItem(r: number, i: number) {
		design.rows[r].splice(i, 1);
		if (design.rows[r].length === 0) design.rows.splice(r, 1);
	}
	function pickHero(event: Event) {
		const file = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
		if (hero.local) URL.revokeObjectURL(hero.local);
		hero = { file, remove: false, local: file ? URL.createObjectURL(file) : null };
	}

	async function save() {
		saving = true;
		failed = null;
		const path = `/legal-entities/${entity}/wallet-pass`;
		try {
			await api(path, {
				method: 'PUT',
				body: {
					design: { ...design, background: ownColor ? design.background || entityColor : null }
				} satisfies Schemas['WalletPassInput']
			});
			if (hero.file) await api(`${path}/hero`, { method: 'PUT', body: hero.file });
			else if (hero.remove) await api(`${path}/hero`, { method: 'DELETE' });
			await invalidateAll();
			toast(m.wallet_saved());
		} catch (e) {
			failed =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		} finally {
			saving = false;
		}
	}
</script>

<PageSection title={m.wallet_title()}>
	{#snippet description()}{m.wallet_description()}{/snippet}
	<div class="grid gap-8 lg:grid-cols-[minmax(0,1fr)_20rem]">
		<Field.FieldGroup>
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="wallet-title">{m.wallet_card_title()}</Field.FieldLabel>
					<Input
						id="wallet-title"
						maxlength={47}
						placeholder={branding?.name}
						bind:value={() => design.card_title ?? '', (v) => (design.card_title = v || null)}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="wallet-subheader">{m.wallet_subheader()}</Field.FieldLabel>
					<Input
						id="wallet-subheader"
						maxlength={40}
						bind:value={() => design.subheader ?? '', (v) => (design.subheader = v || null)}
					/>
				</Field.Field>
			</div>
			<div class="grid gap-4 sm:grid-cols-2">
				<SwitchField
					id="wallet-own-color"
					label={m.wallet_own_color()}
					description={m.wallet_own_color_hint()}
					bind:checked={ownColor}
					onchange={(on) => on && !design.background && (design.background = entityColor)}
				/>
				{#if ownColor}
					<Field.Field>
						<Field.FieldLabel for="wallet-color">{m.wallet_color()}</Field.FieldLabel>
						<ColorPicker
							id="wallet-color"
							bind:value={() => design.background ?? entityColor, (v) => (design.background = v)}
						/>
					</Field.Field>
				{/if}
			</div>
			<SwitchField
				id="wallet-logo"
				label={m.wallet_show_logo()}
				description={branding?.logo ? undefined : m.wallet_no_logo()}
				bind:checked={design.show_logo}
			/>

			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.wallet_rows()}</Field.FieldLegend>
				<Field.FieldDescription>{m.wallet_rows_hint()}</Field.FieldDescription>
				{#each design.rows as row, r (r)}
					<div class="flex flex-col gap-2 rounded-lg border p-3">
						<p class="text-xs font-medium text-muted-foreground">{m.wallet_row({ n: r + 1 })}</p>
						{#each row as item, i (i)}
							<div class="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] gap-2">
								<Choice
									bind:value={item.field}
									aria-label={m.wallet_item_field()}
									items={fieldItems.map((f) => ({
										...f,
										disabled: f.value !== item.field && used.has(f.value)
									}))}
								/>
								<Input
									aria-label={m.wallet_item_label()}
									maxlength={20}
									placeholder={fieldLabels[item.field]()}
									bind:value={() => item.label ?? '', (v) => (item.label = v || null)}
								/>
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.wallet_item_remove()}
									onclick={() => removeItem(r, i)}
								>
									<XIcon />
								</Button>
							</div>
						{/each}
						{#if row.length < MAX_ITEMS && unused.length > 0}
							<Button variant="ghost" size="sm" class="w-fit" onclick={() => addItem(row)}>
								<PlusIcon data-icon="inline-start" />
								{m.wallet_item_add()}
							</Button>
						{/if}
					</div>
				{/each}
				{#if design.rows.length < MAX_ROWS && unused.length > 0}
					<Button variant="outline" size="sm" class="w-fit" onclick={addRow}>
						<PlusIcon data-icon="inline-start" />
						{m.wallet_row_add()}
					</Button>
				{/if}
			</Field.FieldSet>

			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="wallet-barcode">{m.wallet_barcode_text()}</Field.FieldLabel>
					<Choice
						id="wallet-barcode"
						items={barcodeItems}
						bind:value={
							() => design.barcode_text ?? '',
							(v) => (design.barcode_text = (v || null) as Schemas['WalletField'] | null)
						}
					/>
				</Field.Field>
				<SwitchField
					id="wallet-expiry"
					label={m.wallet_expiry_notification()}
					bind:checked={design.expiry_notification}
				/>
			</div>

			<Field.Field>
				<Field.FieldLabel for="wallet-hero">{m.wallet_hero()}</Field.FieldLabel>
				<Input id="wallet-hero" type="file" accept="image/png,image/jpeg" onchange={pickHero} />
				<Field.FieldDescription>{m.wallet_hero_hint()}</Field.FieldDescription>
				{#if heroUrl}
					<Button
						variant="outline"
						size="sm"
						class="w-fit"
						onclick={() => (hero = { file: null, remove: true, local: null })}
					>
						{m.wallet_hero_remove()}
					</Button>
				{/if}
			</Field.Field>

			{#if failed}<ErrorAlert message={failed} />{/if}
			<Button class="w-fit" disabled={saving} onclick={save}>
				{#if saving}<Spinner data-icon="inline-start" />{/if}
				{m.save()}
			</Button>
		</Field.FieldGroup>

		<WalletPreview
			{design}
			{color}
			title={branding?.name ?? ''}
			logo={branding?.logo ?? null}
			hero={heroUrl}
		/>
	</div>

	<div class="flex flex-wrap items-center justify-between gap-3 border-t pt-4">
		<div class="text-sm">
			<p class="font-medium">{m.wallet_issuer()}</p>
			<p class="text-muted-foreground">
				{#if pass.issuer_id}
					{m.wallet_issuer_own({ id: pass.issuer_id, email: pass.account_email ?? '' })}
				{:else if pass.platform_issuer}
					{m.wallet_issuer_platform()}
				{:else}
					{m.wallet_issuer_none()}
				{/if}
			</p>
		</div>
		<div class="flex flex-wrap gap-2">
			<Button variant="outline" size="sm" onclick={() => issuerDialog.edit()}>
				{pass.issuer_id ? m.edit() : m.wallet_issuer_set()}
			</Button>
			{#if pass.issuer_id}
				<Button
					variant="ghost"
					size="sm"
					onclick={() =>
						(confirmation = {
							title: m.wallet_issuer_remove_confirm(),
							detail: pass.platform_issuer ? m.wallet_issuer_platform() : m.wallet_issuer_none(),
							run: () => api(`/legal-entities/${entity}/wallet-pass/issuer`, { method: 'DELETE' })
						})}>{m.delete()}</Button
				>
			{/if}
		</div>
	</div>
</PageSection>

<WalletIssuerDialog bind:this={issuerDialog} {entity} />
<ConfirmDialog bind:confirmation />
