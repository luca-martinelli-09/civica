<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { kindName } from '#lib/notices.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { date, dateTime, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	let {
		personId,
		consents,
		kinds
	}: { personId: string; consents: Schemas['PersonConsent'][]; kinds: Schemas['ConsentKind'][] } =
		$props();

	const statuses: Record<string, () => string> = {
		missing: m.consent_status_missing,
		granted: m.consent_status_granted,
		revoked: m.consent_status_revoked,
		denied: m.consent_status_denied,
		pending_signature: m.consent_status_pending_signature,
		to_confirm: m.consent_status_to_confirm
	};
	const channels: Record<string, () => string> = {
		desk: m.consents_channel_desk,
		paper: m.consents_channel_paper,
		paper_import: m.consents_channel_paper,
		online: m.consents_channel_online
	};
	/** Un no senza un consenso prima (la casella non spuntata) è un rifiuto, non una revoca. */
	const actLabel = (history: Schemas['ConsentAct'][], i: number) =>
		history[i].granted
			? m.consents_given()
			: history.slice(0, i).some((a) => a.granted)
				? m.consents_revoked()
				: m.consents_refused();
	type C = Schemas['PersonConsent'];
	const columns: Column<C>[] = [
		{ label: m.consents_col_notice(), cell: noticeCell, primary: true },
		{
			label: m.family_guardians(),
			cell: guardiansCell,
			from: 'lg',
			has: (c) => !c.subject_decides && c.guardians.length > 0
		},
		{ label: m.enrolled_status(), cell: statusCell, end: true }
	];

	let open = $state(false);
	let current = $state<Schemas['PersonConsent'] | null>(null);
	let form = $state({
		by: '',
		granted: 'true',
		declaration: false,
		given_on: today(),
		channel: 'desk'
	});
	// prima di un consenso il no è un rifiuto (casella non spuntata), dopo è una revoca
	const neverGranted = $derived(!current?.history.some((a) => a.granted));
	const needsDeclaration = $derived(
		current?.guardian_signature_rule === 'one_with_declaration' &&
			current.guardians.length > 1 &&
			form.by !== '' &&
			form.granted === 'true'
	);

	function record(c: Schemas['PersonConsent']) {
		current = c;
		// chi decide da sé è proposto per primo; altrimenti il primo tutore che non ha firmato
		const missing = c.guardians.find((g) => !g.given) ?? c.guardians[0];
		form = {
			by: c.subject_decides || !missing ? '' : missing.id,
			granted: c.status === 'granted' ? 'false' : 'true',
			declaration: false,
			given_on: today(),
			channel: 'desk'
		};
		open = true;
	}

	const save = () =>
		api(`/persons/${personId}/consents`, {
			method: 'POST',
			body: {
				notice_id: current!.notice_id,
				granted: form.granted === 'true',
				given_by_person_id: form.by || null,
				declaration: needsDeclaration && form.declaration,
				given_on: form.given_on || null,
				channel: form.channel
			} satisfies Schemas['PersonConsentInput']
		});
</script>

{#snippet noticeCell(c: C)}
	<span class="flex flex-col">
		<span class="font-medium">
			{kindName(kinds, c.kind)}
			<span class="font-normal text-muted-foreground">
				· {m.notices_version({ version: c.version })}
			</span>
		</span>
		{#if c.older_version}
			<span class="text-xs text-muted-foreground">{m.consents_older_version()}</span>
		{/if}
	</span>
{/snippet}
{#snippet guardiansCell(c: C)}
	{!c.subject_decides && c.guardians.length > 0
		? c.guardians.map((g) => `${g.given ? '✓' : '–'} ${g.name}`).join(' · ')
		: '—'}
{/snippet}
{#snippet statusCell(c: C)}
	<Badge variant={c.status === 'granted' ? 'secondary' : 'outline'}>
		{statuses[c.status]?.() ?? c.status}
	</Badge>
{/snippet}
{#snippet menu(c: C)}
	<Button size="sm" variant="outline" onclick={() => record(c)}>{m.consents_record()}</Button>
{/snippet}
{#snippet history(c: C)}
	<ul class="flex flex-col gap-0.5 text-xs text-muted-foreground">
		{#each c.history as a, i (a.id)}
			<li>
				<span title={m.consents_recorded_at({ at: dateTime(a.recorded_at) })}
					>{date(a.given_on)}</span
				>
				· {actLabel(c.history, i)}
				· {channels[a.channel]?.() ?? a.channel}
				· {a.given_by_name ?? m.consents_subject()}
				· {m.notices_version({ version: a.version })}
				{#if a.declaration}· {m.consents_declaration_short()}{/if}
			</li>
		{/each}
	</ul>
{/snippet}

<PageSection bare title={m.consents_title()}>
	<DataTable
		rows={consents}
		key={(c) => c.notice_id}
		name={(c) => kindName(kinds, c.kind)}
		label={m.consents_title()}
		{columns}
		{menu}
		details={history}
		hasDetails={(c) => c.history.length > 0}
		empty={{ title: m.consents_empty() }}
	/>
</PageSection>

<FormDialog bind:open title={current?.title ?? ''} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="consent-by">{m.consents_by()}</Field.FieldLabel>
			<Choice
				id="consent-by"
				items={[
					{ value: '', label: m.consents_subject() },
					...(current?.guardians ?? []).map((g) => ({ value: g.id, label: g.name }))
				]}
				bind:value={form.by}
			/>
			{#if current && !current.subject_decides}
				<Field.FieldDescription>{m.consents_guardian_hint()}</Field.FieldDescription>
			{/if}
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="consent-granted">{m.consents_choice()}</Field.FieldLabel>
			<Choice
				id="consent-granted"
				items={[
					{ value: 'true', label: m.consents_give() },
					{ value: 'false', label: neverGranted ? m.consents_deny() : m.consents_revoke() }
				]}
				bind:value={form.granted}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="consent-channel">{m.consents_channel()}</Field.FieldLabel>
			<Choice
				id="consent-channel"
				items={[
					{ value: 'desk', label: m.consents_channel_desk() },
					{ value: 'paper', label: m.consents_channel_paper() }
				]}
				bind:value={form.channel}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="consent-given-on">{m.consents_given_on()}</Field.FieldLabel>
			<DatePicker id="consent-given-on" bind:value={form.given_on} max={today()} required />
		</Field.Field>
		{#if needsDeclaration}
			<Field.Field orientation="horizontal">
				<Checkbox id="consent-declaration" bind:checked={form.declaration} />
				<Field.FieldLabel for="consent-declaration" class="font-normal">
					{m.signatures_declaration()}
				</Field.FieldLabel>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
