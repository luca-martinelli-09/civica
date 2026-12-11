<script lang="ts">
	import { setContext } from 'svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I recapiti di una persona o di un'organizzazione (email, telefono, PEC, sito, social…). */
	let {
		owner,
		points,
		primary = {}
	}: {
		owner: { person_id: string } | { organization_id: string };
		points: Schemas['ContactPoint'][];
		/** Email e telefono della scheda: in cima, si cambiano da «Modifica». */
		primary?: { email?: string | null; phone?: string | null; emailSuppressed?: boolean };
	} = $props();
	const main = $derived(
		[
			primary.email && { kind: 'email', value: primary.email },
			primary.phone && { kind: 'phone', value: primary.phone }
		].filter((x): x is { kind: string; value: string } => !!x)
	);

	const kinds: Record<string, () => string> = {
		email: m.contacts_kind_email,
		phone: m.contacts_kind_phone,
		pec: m.contacts_kind_pec,
		website: m.contacts_kind_website,
		social: m.contacts_kind_social,
		other: m.contacts_kind_other
	};
	const href = (p: Schemas['ContactPoint']) =>
		p.kind === 'email' || p.kind === 'pec'
			? `mailto:${p.value}`
			: p.kind === 'phone'
				? `tel:${p.value}`
				: p.kind === 'website' && /^https?:\/\//.test(p.value)
					? p.value
					: null;

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state({ kind: 'phone', value: '', label: '' });

	function edit(p?: Schemas['ContactPoint']) {
		editing = p?.id ?? null;
		form = { kind: p?.kind ?? 'phone', value: p?.value ?? '', label: p?.label ?? '' };
		open = true;
	}

	const save = () => {
		const body = {
			...owner,
			kind: form.kind,
			value: form.value,
			label: form.label || null
		} satisfies Schemas['ContactPointInput'];
		return editing
			? api(`/contact-points/${editing}`, { method: 'PUT', body })
			: api('/contact-points', { method: 'POST', body });
	};

	// i recapiti della scheda (in cima, senza menu) e gli altri, in un'unica tabella
	type Row = {
		id: string;
		kind: string;
		value: string;
		label?: string | null;
		point?: Schemas['ContactPoint'];
	};
	const rows = $derived<Row[]>([
		...main.map((p) => ({ id: `main-${p.kind}`, ...p })),
		...points.map((p) => ({ id: p.id, kind: p.kind, value: p.value, label: p.label, point: p }))
	]);
	const columns: Column<Row>[] = [
		{ label: m.contacts_point_kind(), cell: kindCell },
		{ label: m.contacts_point_value(), cell: valueCell, primary: true }
	];
	// una sotto-sezione della panoramica: lo stato vuoto è la riga compatta
	setContext('in-card', true);
</script>

{#snippet value(p: { kind: string; value: string })}
	{@const link = href(p as Schemas['ContactPoint'])}
	{#if link}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- mailto, tel o sito esterno -->
		<a class="break-all underline-offset-4 hover:underline" href={link}>{p.value}</a>
	{:else}
		<span class="break-all">{p.value}</span>
	{/if}
{/snippet}

{#snippet kindCell(r: Row)}<span class="text-muted-foreground">{kinds[r.kind]?.() ?? r.kind}</span
	>{/snippet}
{#snippet valueCell(r: Row)}
	<div class="flex min-w-0 flex-wrap items-center gap-x-2">
		{@render value(r)}
		{#if !r.point}
			<span class="text-xs text-muted-foreground" title={m.contacts_primary_hint()}
				>{m.contacts_primary()}</span
			>
			{#if r.kind === 'email' && primary.emailSuppressed}
				<Badge variant="destructive" title={m.person_email_suppressed_hint()}>
					{m.person_email_suppressed()}
				</Badge>
			{/if}
		{:else if r.label}<span class="w-full text-xs text-muted-foreground">{r.label}</span>{/if}
	</div>
{/snippet}
{#snippet menu(r: Row)}
	{#if r.point}
		{@const p = r.point}
		<RowMenu
			name={p.value}
			actions={[{ label: m.edit(), onselect: () => edit(p) }]}
			remove={{ run: () => api(`/contact-points/${p.id}`, { method: 'DELETE' }) }}
		/>
	{/if}
{/snippet}

<!-- una sezione della panoramica, come Identità e Indirizzo -->
<section class="flex flex-col gap-2">
	<div class="flex items-center justify-between gap-2">
		<h2 class="text-sm font-semibold">{m.contacts_points_title()}</h2>
		<Button variant="outline" size="sm" class="-my-1.5" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_point_add()}
		</Button>
	</div>
	<DataTable
		{rows}
		key={(r) => r.id}
		name={(r) => r.value}
		label={m.contacts_points_title()}
		{columns}
		{menu}
		empty={{ title: m.contacts_points_empty() }}
	/>
</section>

<FormDialog
	bind:open
	title={editing ? m.contacts_point_edit_title() : m.contacts_point_add()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="cp-kind">{m.contacts_point_kind()}</Field.FieldLabel>
			<Choice
				id="cp-kind"
				items={Object.entries(kinds).map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cp-value">{m.contacts_point_value()}</Field.FieldLabel>
			<Input id="cp-value" required bind:value={form.value} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cp-label">{m.contacts_point_label()}</Field.FieldLabel>
			<Input id="cp-label" placeholder={m.contacts_point_label_hint()} bind:value={form.label} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
