<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { AudienceOptions } from './options.js';

	/**
	 * Un avviso nuovo (dove, a chi, testo, periodo e primo piano) o la sua modifica: quello già
	 * partito per email mostra testo e destinatari in sola lettura.
	 */
	let {
		announcement: a = null,
		options
	}: { announcement?: Schemas['Announcement'] | null; options: AudienceOptions } = $props();
	type Address = Schemas['AnnouncementAddress'];
	const list = resolve('/(app)/avvisi');

	// svelte-ignore state_referenced_locally
	let form = $state({
		channel: a && !a.send_email ? 'portal' : 'email',
		title: a?.title ?? '',
		body: a?.body ?? '',
		kind: a?.audience_kind ?? '',
		target: a?.audience_id ?? '',
		from: a?.visible_from ?? '',
		until: a?.visible_until ?? '',
		featured: a?.featured ?? false
	});
	const email = $derived(form.channel === 'email');
	const sent = $derived(a?.send_email ?? false);

	const targets = $derived(
		options[form.kind as keyof AudienceOptions]?.map((t) => ({ value: t.id, label: t.name })) ?? []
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
		if (!body || sent) return;
		let stale = false;
		api<Schemas['AudiencePreview']>('/announcement-previews', { method: 'POST', body })
			.then((p) => !stale && (preview = p))
			.catch((e) => !stale && (previewError = errorText(e)));
		return () => (stale = true);
	});

	async function save() {
		// per email il periodo conta solo in primo piano
		const period = !email || form.featured;
		const body = {
			title: form.title,
			body: form.body,
			...audience!,
			send_email: email,
			visible_from: (period && form.from) || null,
			visible_until: (period && form.until) || null,
			featured: form.featured
		} satisfies Schemas['AnnouncementInput'];
		if (a) return api(`/announcements/${a.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Saved']>('/announcements', { method: 'POST', body });
		await goto(resolve('/(app)/avvisi/[id]', { id }), { replaceState: true });
	}

	let confirmation = $state<Confirmation | null>(null);
	const remove = () =>
		(confirmation = {
			title: m.row_delete_title({ name: a!.title }),
			detail: m.an_delete_hint(),
			run: async () => {
				await api(`/announcements/${a!.id}`, { method: 'DELETE' });
				await goto(list);
			}
		});

	const columns: Column<Address>[] = [
		{ label: m.people_name(), cell: nameCell, primary: true },
		{ label: m.login_email(), cell: emailCell },
		{ label: m.inj_status(), cell: skippedCell, has: (x) => x.skipped }
	];
</script>

{#snippet nameCell(x: Address)}{x.name}{/snippet}
{#snippet emailCell(x: Address)}{x.email}{/snippet}
{#snippet skippedCell(x: Address)}
	{#if x.skipped}<Chip tone="muted">{m.an_skipped()}</Chip>{/if}
{/snippet}
{#snippet removeButton()}
	<Button variant="destructive" onclick={remove}>{m.delete()}</Button>
{/snippet}

<FormPage
	value={form}
	title={a ? a.title : m.an_new()}
	description={sent ? m.an_locked_hint() : !a && email ? m.an_irreversible() : undefined}
	crumbs={[{ label: m.nav_announcements(), href: list }]}
	cancelHref={a ? undefined : list}
	doneMessage={a ? undefined : email ? m.an_sent() : m.an_published()}
	submitLabel={a
		? undefined
		: !email
			? m.an_publish()
			: preview
				? m.an_send_to({ emails: preview.emails })
				: m.an_send()}
	extra={a && !sent ? removeButton : undefined}
	onsubmit={save}
>
	{#if a && sent}
		<FormSection title={m.an_body()} columns={1}>
			<DescList
				items={[
					{
						label: m.an_to(),
						value: a.audience_kind === 'all' ? m.an_all_short() : a.audience_name
					},
					{ label: m.an_people(), value: a.people },
					{ label: m.an_emails(), value: a.emails },
					{ label: m.an_sent_at(), value: dateTime(a.created_at) }
				]}
			/>
			<div class="border-t pt-4">
				<p class="max-w-prose text-sm whitespace-pre-line">{a.body}</p>
			</div>
		</FormSection>
	{:else}
		<FormSection
			title={m.an_to()}
			description={email ? m.an_audience_hint() : m.an_audience_hint_portal()}
		>
			{#if !a}
				<Field.Field class="md:col-span-2">
					<Field.FieldLabel for="an-channel">{m.an_channel()}</Field.FieldLabel>
					<Choice
						id="an-channel"
						items={[
							{ value: 'email', label: m.an_channel_email() },
							{ value: 'portal', label: m.an_channel_portal() }
						]}
						bind:value={form.channel}
					/>
					<Field.FieldDescription
						>{email
							? m.an_channel_email_hint()
							: m.an_channel_portal_hint()}</Field.FieldDescription
					>
				</Field.Field>
			{/if}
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
				{:else if !preview}
					<p class="text-sm text-muted-foreground">
						{email ? m.an_preview_choose() : m.an_preview_portal_choose()}
					</p>
				{:else if !email}
					<p class="text-sm font-medium" role="status">
						{m.an_preview_portal({ people: preview.people })}
					</p>
				{:else}
					<p class="text-sm font-medium" role="status">
						{m.an_preview({ people: preview.people, emails: preview.emails })}
					</p>
					{#if preview.addresses.length}
						<DataTable
							rows={preview.addresses}
							key={(x) => x.email}
							label={m.an_to()}
							{columns}
							paged
						/>
						{#if preview.addresses.some((x) => x.skipped)}
							<p class="text-xs text-muted-foreground">{m.an_skipped_hint()}</p>
						{/if}
					{:else}
						<p class="text-sm text-muted-foreground">{m.an_preview_nobody()}</p>
					{/if}
				{/if}
			</div>
		</FormSection>
		<FormSection title={m.an_body()} columns={1}>
			<Field.Field>
				<Field.FieldLabel for="an-title">{email ? m.an_title() : m.an_heading()}</Field.FieldLabel>
				<Input id="an-title" required maxlength={200} bind:value={form.title} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="an-body">{m.an_body()}</Field.FieldLabel>
				<Textarea id="an-body" required rows={10} maxlength={10000} bind:value={form.body} />
				{#if email}<Field.FieldDescription>{m.an_body_hint()}</Field.FieldDescription>{/if}
			</Field.Field>
		</FormSection>
	{/if}
	<FormSection
		title={m.an_visibility()}
		description={email ? m.an_visibility_hint_email() : m.an_visibility_hint()}
	>
		<SwitchField
			id="an-featured"
			label={m.an_featured()}
			bind:checked={form.featured}
			class="md:col-span-2"
		/>
		{#if !email || form.featured}
			<Field.Field>
				<Field.FieldLabel for="an-from">{m.period_from()}</Field.FieldLabel>
				<DatePicker id="an-from" bind:value={form.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="an-until">{m.period_to()}</Field.FieldLabel>
				<DatePicker id="an-until" min={form.from || undefined} bind:value={form.until} />
			</Field.Field>
		{/if}
	</FormSection>
</FormPage>

<ConfirmDialog bind:confirmation />
