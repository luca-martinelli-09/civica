<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { reload } from '#lib/reload.js';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import type { FilterField } from '#lib/filters.js';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import { kindName } from '#lib/notices.js';
	import KindsCard from './kinds-card.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const byKind = $derived(
		data.kinds
			.map(({ code }) => ({ kind: code, notices: data.notices.filter((n) => n.kind === code) }))
			.filter((g) => g.notices.length > 0)
	);

	const entityField: FilterField = $derived({
		key: 'entita',
		label: m.ms_entity(),
		icon: Building2Icon,
		kind: 'select',
		fixed: true,
		options: data.entities.map((e) => ({ value: e.id, label: e.name })),
		default: [data.entity]
	});

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state(blank());
	let error = $state<string | null>(null);

	function blank(n?: Schemas['Notice']) {
		return {
			kind: n?.kind ?? data.kinds.find((k) => !k.archived)?.code ?? 'privacy',
			version: n?.version ?? String(new Date().getFullYear()),
			locale: n?.locale ?? 'it',
			title: n?.title ?? '',
			body: n?.body ?? '',
			// vuoto: fino ai 18 anni decide il tutore
			self_consent_age: (n ? (n.self_consent_age ?? null) : 14) as number | null,
			guardian_signature_rule: n?.guardian_signature_rule ?? 'one'
		};
	}

	/** Nuova informativa, eventualmente come nuova versione di una esistente. */
	function edit(n?: Schemas['Notice'], newVersion = false) {
		editing = n && !newVersion ? n.id : null;
		form = blank(n);
		if (newVersion) form.version = '';
		open = true;
	}

	const save = () => {
		const body = {
			...form,
			legal_entity_id: data.entity,
			self_consent_age: form.self_consent_age ?? null
		} satisfies Schemas['NoticeInput'];
		return editing
			? api(`/notices/${editing}`, { method: 'PUT', body })
			: api('/notices', { method: 'POST', body });
	};

	async function publish(n: Schemas['Notice']) {
		error = null;
		try {
			await api(`/notices/${n.id}/publication`, { method: 'POST' });
			await reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	type N = Schemas['Notice'];
	const columns: Column<N>[] = [
		{ label: m.notices_title_label(), cell: titleCell, primary: true },
		{ label: m.notices_version_label(), cell: versionCell },
		{ label: m.notices_locale(), cell: localeCell, from: 'lg' },
		{ label: m.set_col_status(), cell: statusCell, end: true }
	];
	const archived = (n: N) => !!data.kinds.find((k) => k.code === n.kind)?.archived;
	const actions = (n: N) =>
		!n.published_at
			? [
					{ label: m.edit(), onselect: () => edit(n) },
					{ label: m.notices_publish(), onselect: () => publish(n) }
				]
			: !n.retired_at && !archived(n)
				? [{ label: m.notices_new_version(), onselect: () => edit(n, true) }]
				: [];
</script>

{#snippet titleCell(n: N)}<span class="font-medium">{n.title}</span>{/snippet}
{#snippet versionCell(n: N)}{n.version}{/snippet}
{#snippet localeCell(n: N)}{n.locale}{/snippet}
{#snippet statusCell(n: N)}
	{#if n.retired_at}
		<span class="text-xs text-muted-foreground"
			>{m.notices_retired({ date: date(n.retired_at) })}</span
		>
	{:else if n.published_at}
		<Badge variant="secondary">{m.notices_published({ date: date(n.published_at) })}</Badge>
	{:else}
		<Badge>{m.notices_draft()}</Badge>
	{/if}
{/snippet}
{#snippet menu(n: N)}
	<RowMenu
		name={n.title}
		actions={actions(n)}
		remove={n.published_at
			? undefined
			: { run: () => api(`/notices/${n.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

<svelte:head><title>{m.notices_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.notices_title()} description={m.notices_description()}>
	<Button onclick={() => edit()} disabled={!data.entity}>
		<PlusIcon data-icon="inline-start" />
		{m.notices_new()}
	</Button>
</PageHeader>

<div class="flex flex-col gap-4">
	{#if data.entities.length > 1}<FilterBar fields={[entityField]} search={false} />{/if}
	{#if error}<ErrorAlert message={error} />{/if}
	<KindsCard kinds={data.kinds} />

	{#each byKind as g (g.kind)}
		<PageSection bare title={kindName(data.kinds, g.kind)}>
			<DataTable
				rows={g.notices}
				key={(n) => n.id}
				name={(n) => n.title}
				label={kindName(data.kinds, g.kind)}
				{columns}
				{menu}
				muted={(n) => !!n.retired_at}
			/>
		</PageSection>
	{:else}
		<EmptyState title={m.notices_empty()} />
	{/each}
</div>

<FormDialog bind:open title={editing ? form.title : m.notices_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="notice-kind">{m.cards_kind()}</Field.FieldLabel>
				<Choice
					id="notice-kind"
					items={data.kinds
						.filter((k) => !k.archived || k.code === form.kind)
						.map((k) => ({ value: k.code, label: kindName(data.kinds, k.code) }))}
					bind:value={form.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-version">{m.notices_version_label()}</Field.FieldLabel>
				<Input id="notice-version" required bind:value={form.version} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-locale">{m.notices_locale()}</Field.FieldLabel>
				<Input id="notice-locale" required bind:value={form.locale} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="notice-title">{m.notices_title_label()}</Field.FieldLabel>
			<Input id="notice-title" required bind:value={form.title} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="notice-body">{m.notices_body()}</Field.FieldLabel>
			<Textarea id="notice-body" required rows={8} bind:value={form.body} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="notice-age">{m.notices_self_age()}</Field.FieldLabel>
				<Input id="notice-age" type="number" min="0" max="18" bind:value={form.self_consent_age} />
				<Field.FieldDescription>{m.notices_self_age_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-rule">{m.signature_rule()}</Field.FieldLabel>
				<Choice
					id="notice-rule"
					items={[
						{ value: 'one', label: m.signature_rule_one() },
						{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
						{ value: 'both', label: m.signature_rule_both() }
					]}
					bind:value={form.guardian_signature_rule}
				/>
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
