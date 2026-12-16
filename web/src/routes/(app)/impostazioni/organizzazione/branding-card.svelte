<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import ImageIcon from '@lucide/svelte/icons/image';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	let { branding }: { branding: Schemas['Branding'][] } = $props();

	let open = $state(false);
	let editing = $state<Schemas['Branding'] | null>(null);
	let followTenant = $state(true);
	let ownColor = $state('#1f1d1a');
	let secondary = $state('#6b655c');
	let file = $state<File | null>(null);
	let removeLogo = $state(false);
	let localLogo = $state<string | null>(null);
	// firme di presidente e segretario: un file nuovo, o da togliere
	const roles = ['president', 'secretary'] as const;
	type Role = (typeof roles)[number];
	let signatures = $state<
		Record<Role, { file: File | null; remove: boolean; local: string | null }>
	>({
		president: { file: null, remove: false, local: null },
		secretary: { file: null, remove: false, local: null }
	});
	const signatureOf = (role: Role) =>
		signatures[role].remove
			? null
			: (signatures[role].local ?? editing?.[`${role}_signature`] ?? null);
	const roleLabel: Record<Role, () => string> = {
		president: m.brand_signature_president,
		secretary: m.brand_signature_secretary
	};
	function pickSignature(role: Role, event: Event) {
		const f = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
		if (signatures[role].local) URL.revokeObjectURL(signatures[role].local!);
		signatures[role] = { file: f, remove: false, local: f ? URL.createObjectURL(f) : null };
	}

	// stessa formula del server (WCAG 2.1): qui solo per dare il risultato mentre si sceglie
	function contrast(hex: string) {
		const channels = (hex.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i) ?? []).slice(1);
		if (channels.length !== 3) return 1;
		const [r, g, b] = channels.map((c) => {
			const v = parseInt(c, 16) / 255;
			return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
		});
		return Math.round((1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05)) * 100) / 100;
	}
	const primary = $derived(followTenant && editing ? editing.tenant_color : ownColor);
	const ratio = $derived(contrast(primary));
	const logo = $derived(removeLogo ? null : (localLogo ?? editing?.logo ?? null));

	function edit(b: Schemas['Branding']) {
		editing = b;
		followTenant = !b.own_color;
		ownColor = b.primary_color;
		secondary = b.secondary_color;
		file = null;
		removeLogo = false;
		localLogo = null;
		signatures = {
			president: { file: null, remove: false, local: null },
			secretary: { file: null, remove: false, local: null }
		};
		open = true;
	}

	function pick(event: Event) {
		file = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
		removeLogo = false;
		if (localLogo) URL.revokeObjectURL(localLogo);
		localLogo = file ? URL.createObjectURL(file) : null;
	}

	async function save() {
		const path = `/legal-entities/${editing!.legal_entity_id}/branding`;
		await api(path, {
			method: 'PUT',
			body: {
				primary_color: followTenant ? null : ownColor,
				secondary_color: secondary
			} satisfies Schemas['ColorsInput']
		});
		if (file) await api(`${path}/logo`, { method: 'PUT', body: file });
		else if (removeLogo) await api(`${path}/logo`, { method: 'DELETE' });
		for (const role of roles) {
			const sig = signatures[role];
			if (sig.file) await api(`${path}/signatures/${role}`, { method: 'PUT', body: sig.file });
			else if (sig.remove) await api(`${path}/signatures/${role}`, { method: 'DELETE' });
		}
	}
	type B = Schemas['Branding'];
	const columns: Column<B>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.brand_col_colors(), cell: colorsCell, noMobile: true }
	];
</script>

{#snippet nameCell(b: B)}
	<span class="flex items-center gap-3">
		<span class="flex size-10 shrink-0 items-center justify-center rounded-md border bg-white">
			{#if b.logo}
				<img src={b.logo} alt="" class="max-h-8 max-w-8 object-contain" />
			{:else}
				<ImageIcon class="text-muted-foreground" />
			{/if}
		</span>
		<span class="font-medium">{b.name}</span>
	</span>
{/snippet}
{#snippet colorsCell(b: B)}
	<span class="flex gap-1" aria-hidden="true">
		<span class="size-5 rounded-full border" style:background={b.primary_color}></span>
		<span class="size-5 rounded-full border" style:background={b.secondary_color}></span>
	</span>
{/snippet}
{#snippet menu(b: B)}
	<RowMenu name={b.name} actions={[{ label: m.edit(), onselect: () => edit(b) }]} />
{/snippet}

<PageSection bare title={m.brand_title()}>
	{#snippet description()}{m.brand_description()}{/snippet}
	{#if branding.length > 0}
		<DataTable
			rows={branding}
			key={(b) => b.legal_entity_id}
			name={(b) => b.name}
			label={m.brand_title()}
			{columns}
			{menu}
		/>
	{/if}
</PageSection>

<FormDialog bind:open title={editing?.name ?? ''} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="brand-logo">{m.brand_logo()}</Field.FieldLabel>
			<Input
				id="brand-logo"
				type="file"
				accept="image/png,image/jpeg,image/webp,image/svg+xml"
				onchange={pick}
			/>
			<Field.FieldDescription>{m.brand_logo_hint()}</Field.FieldDescription>
			{#if logo}
				<Button
					variant="outline"
					size="sm"
					class="w-fit"
					onclick={() => {
						removeLogo = true;
						file = null;
					}}
				>
					{m.brand_logo_remove()}
				</Button>
			{/if}
		</Field.Field>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.brand_signatures()}</Field.FieldLegend>
			<Field.FieldDescription>{m.brand_signatures_hint()}</Field.FieldDescription>
			<div class="grid gap-4 sm:grid-cols-2">
				{#each roles as role (role)}
					{@const current = signatureOf(role)}
					<Field.Field>
						<Field.FieldLabel for="brand-sig-{role}">{roleLabel[role]()}</Field.FieldLabel>
						<Input
							id="brand-sig-{role}"
							type="file"
							accept="image/png,image/jpeg,image/webp"
							onchange={(e) => pickSignature(role, e)}
						/>
						{#if current}
							<div class="flex items-center gap-2">
								<img src={current} alt="" class="h-10 w-auto rounded border bg-white p-1" />
								<Button
									variant="ghost"
									size="sm"
									onclick={() => (signatures[role] = { file: null, remove: true, local: null })}
								>
									{m.brand_signature_remove()}
								</Button>
							</div>
						{/if}
					</Field.Field>
				{/each}
			</div>
		</Field.FieldSet>
		<SwitchField
			id="brand-follow"
			label={m.brand_follow()}
			description={m.brand_follow_hint()}
			bind:checked={followTenant}
		/>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field data-invalid={ratio < 3 ? true : undefined}>
				<Field.FieldLabel for="brand-primary">{m.brand_primary()}</Field.FieldLabel>
				<div class="flex gap-2">
					<Input
						type="color"
						class="w-12 p-1"
						aria-label={m.brand_primary()}
						disabled={followTenant}
						bind:value={() => primary, (v) => (ownColor = v)}
					/>
					<Input
						id="brand-primary"
						class="font-mono"
						aria-invalid={ratio < 3 ? true : undefined}
						disabled={followTenant}
						bind:value={() => primary, (v) => (ownColor = v)}
					/>
				</div>
				<Field.FieldDescription>
					{ratio < 3 ? m.brand_contrast_low() : m.brand_contrast({ ratio })}
				</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="brand-secondary">{m.brand_secondary()}</Field.FieldLabel>
				<div class="flex gap-2">
					<Input
						type="color"
						class="w-12 p-1"
						aria-label={m.brand_secondary()}
						bind:value={secondary}
					/>
					<Input id="brand-secondary" class="font-mono" bind:value={secondary} />
				</div>
			</Field.Field>
		</div>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.brand_preview()}</Field.FieldLegend>
			<!-- la carta è bianca anche nel tema scuro: l'anteprima mostra il foglio -->
			<div
				class="flex items-center gap-3 rounded-md border bg-white p-3 text-black"
				style:border-bottom="3px solid {primary}"
			>
				{#if logo}<img src={logo} alt="" class="h-10 w-auto" />{/if}
				<div class="flex min-w-0 flex-col">
					<span class="truncate font-semibold" style:color={primary}>{editing?.name}</span>
					<span class="text-xs" style:color={secondary}>C.F. · {m.org_address()}</span>
				</div>
			</div>
		</Field.FieldSet>
	</Field.FieldGroup>
</FormDialog>
