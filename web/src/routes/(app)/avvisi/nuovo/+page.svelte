<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Un avviso nuovo: testo, a chi, e chi lo riceve davvero prima di inviarlo. */
	let { data }: PageProps = $props();
	type Address = Schemas['AnnouncementAddress'];
	const back = resolve('/(app)/avvisi');

	let form = $state({ title: '', body: '', kind: '', target: '' });
	const targets = $derived(
		{ section: data.units, offer: data.offers, group: data.groups }[form.kind]?.map((t) => ({
			value: t.id,
			label: t.name
		})) ?? []
	);
	const audience = $derived(
		form.kind === 'all' || (form.kind && form.target)
			? { audience_kind: form.kind, audience_id: form.target || null }
			: null
	);
	let preview = $state<Schemas['AudiencePreview'] | null>(null);
	let previewError = $state<string | null>(null);
	$effect(() => {
		const body = audience;
		preview = null;
		previewError = null;
		if (!body) return;
		let stale = false;
		api<Schemas['AudiencePreview']>('/announcement-previews', { method: 'POST', body })
			.then((p) => !stale && (preview = p))
			.catch((e) => !stale && (previewError = errorText(e)));
		return () => (stale = true);
	});

	const send = () =>
		api('/announcements', {
			method: 'POST',
			body: {
				title: form.title,
				body: form.body,
				...audience!
			} satisfies Schemas['AnnouncementInput']
		});
	const columns: Column<Address>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.login_email(), cell: emailCell },
		{ label: m.inj_status(), cell: skippedCell, has: (a) => a.skipped }
	];
</script>

{#snippet nameCell(a: Address)}{a.name}{/snippet}
{#snippet emailCell(a: Address)}{a.email}{/snippet}
{#snippet skippedCell(a: Address)}
	{#if a.skipped}<Chip tone="muted">{m.an_skipped()}</Chip>{/if}
{/snippet}

<svelte:head><title>{m.an_new()} · {m.app_name()}</title></svelte:head>

<FormPage
	value={form}
	title={m.an_new()}
	description={m.an_irreversible()}
	crumbs={[{ label: m.nav_announcements(), href: back }]}
	cancelHref={back}
	doneHref={back}
	doneMessage={m.an_sent()}
	submitLabel={preview ? m.an_send_to({ emails: preview.emails }) : m.an_send()}
	onsubmit={send}
>
	<FormSection title={m.an_to()} description={m.an_audience_hint()}>
		<Field.Field>
			<Field.FieldLabel for="an-kind">{m.an_to()}</Field.FieldLabel>
			<Choice
				id="an-kind"
				items={[
					{ value: 'all', label: m.an_all() },
					{ value: 'section', label: m.an_section() },
					{ value: 'offer', label: m.an_offer() },
					{ value: 'group', label: m.an_group() }
				]}
				bind:value={form.kind}
				onchange={() => (form.target = '')}
			/>
		</Field.Field>
		{#if form.kind && form.kind !== 'all'}
			<Field.Field>
				<Field.FieldLabel for="an-target">{m.an_which()}</Field.FieldLabel>
				<SearchChoice id="an-target" items={targets} bind:value={form.target} />
			</Field.Field>
		{/if}
		<div class="flex flex-col gap-3 md:col-span-2">
			{#if previewError}
				<ErrorAlert message={previewError} />
			{:else if preview}
				<p class="text-sm font-medium" role="status">
					{m.an_preview({ people: preview.people, emails: preview.emails })}
				</p>
				{#if preview.addresses.length}
					<DataTable
						rows={preview.addresses}
						key={(a) => a.email}
						label={m.an_to()}
						{columns}
						paged
					/>
					{#if preview.addresses.some((a) => a.skipped)}
						<p class="text-xs text-muted-foreground">{m.an_skipped_hint()}</p>
					{/if}
				{:else}
					<p class="text-sm text-muted-foreground">{m.an_preview_nobody()}</p>
				{/if}
			{:else}
				<p class="text-sm text-muted-foreground">{m.an_preview_choose()}</p>
			{/if}
		</div>
	</FormSection>
	<FormSection title={m.an_body()} columns={1}>
		<Field.Field>
			<Field.FieldLabel for="an-title">{m.an_title()}</Field.FieldLabel>
			<Input id="an-title" required maxlength={200} bind:value={form.title} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="an-body">{m.an_body()}</Field.FieldLabel>
			<Textarea id="an-body" required rows={10} maxlength={10000} bind:value={form.body} />
			<Field.FieldDescription>{m.an_body_hint()}</Field.FieldDescription>
		</Field.Field>
	</FormSection>
</FormPage>
