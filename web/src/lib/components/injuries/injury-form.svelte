<script lang="ts">
	import type { Snippet } from 'svelte';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { time, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { claimStatuses } from './labels.js';

	/** Il modulo di un infortunio, nuovo o da aggiornare. */
	let {
		title,
		injury,
		person = $bindable(null),
		offers,
		policies,
		cancelHref,
		onsubmit,
		extra,
		children
	}: {
		title: string;
		injury?: Schemas['InjuryRow'];
		/** La persona, se il modulo è nuovo e si apre dalla sua scheda. */
		person?: Schemas['PersonRow'] | null;
		offers: Schemas['Offer'][];
		policies: Schemas['InsurancePolicy'][];
		cancelHref?: string;
		onsubmit: (body: Schemas['InjuryInput']) => Promise<unknown>;
		extra?: Snippet;
		children?: Snippet;
	} = $props();

	// svelte-ignore state_referenced_locally
	let form = $state({
		on: injury?.occurred_on ?? today(),
		at: injury?.occurred_time ?? '',
		offer: injury?.offer_id ?? '',
		lesson: injury?.occurrence_id ?? '',
		place: injury?.place ?? '',
		text: injury?.description ?? '',
		policy: injury?.insurance_policy_id ?? '',
		status: injury?.claim_status ?? 'to_report',
		number: injury?.claim_number ?? '',
		claimed: injury?.claimed_on ?? '',
		note: injury?.note ?? ''
	});

	// le lezioni del giorno, per collegare quella in cui è successo
	let lessons = $state<Schemas['OccurrenceRow'][]>([]);
	$effect(() => {
		const day = form.on;
		if (!day) return;
		let stale = false;
		const from = new Date(`${day}T00:00`);
		const to = new Date(`${day}T23:59:59`);
		api<Schemas['OccurrenceRow'][]>(
			`/occurrences?${new URLSearchParams({ from: from.toISOString(), to: to.toISOString() })}`
		)
			.then((l) => !stale && (lessons = l))
			.catch(() => !stale && (lessons = []));
		return () => (stale = true);
	});
	function pickLesson(id: string) {
		const l = lessons.find((x) => x.id === id);
		if (!l) return;
		form.offer = l.offer_id;
		form.place ||= l.space_name ?? '';
	}
	const save = () =>
		onsubmit({
			person_id: injury?.person_id ?? person?.id ?? '',
			occurred_on: form.on,
			occurred_time: form.at || null,
			offer_id: form.offer || null,
			occurrence_id: form.lesson || null,
			place: form.place || null,
			description: form.text,
			insurance_policy_id: form.policy || null,
			claim_status: form.status,
			claim_number: form.number || null,
			claimed_on: form.claimed || null,
			note: form.note || null
		});
</script>

<FormPage
	{title}
	description={injury?.person_name}
	crumbs={[{ label: m.inj_title(), href: resolve('/(app)/infortuni') }]}
	value={{ person: person?.id, form }}
	{cancelHref}
	{extra}
	onsubmit={save}
>
	<FormSection title={m.inj_what()}>
		{#if !injury}
			<div class="md:col-span-2">
				<PersonPicker id="inj-person" label={m.inj_person()} bind:person />
			</div>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="inj-on">{m.inj_on()}</Field.FieldLabel>
			<DatePicker
				id="inj-on"
				required
				bind:value={() => form.on, (v) => ((form.on = v), (form.lesson = ''))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-at">{m.inj_time()}</Field.FieldLabel>
			<Input id="inj-at" type="time" bind:value={form.at} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-lesson">{m.inj_lesson()}</Field.FieldLabel>
			<SearchChoice
				id="inj-lesson"
				items={lessons.map((l) => ({
					value: l.id,
					label: `${time(l.starts_at)} ${[l.offer_name, l.pupil_name].filter(Boolean).join(' · ')}`
				}))}
				bind:value={form.lesson}
				onchange={pickLesson}
			/>
			<Field.FieldDescription>{m.inj_lesson_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-offer">{m.inj_offer()}</Field.FieldLabel>
			<SearchChoice
				id="inj-offer"
				disabled={!!form.lesson}
				items={offers.map((o) => ({ value: o.id, label: o.name }))}
				bind:value={form.offer}
			/>
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="inj-place">{m.inj_place()}</Field.FieldLabel>
			<Input id="inj-place" maxlength={300} bind:value={form.place} />
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="inj-text">{m.inj_text()}</Field.FieldLabel>
			<Textarea id="inj-text" required rows={5} maxlength={5000} bind:value={form.text} />
			<Field.FieldDescription>{m.inj_text_hint()}</Field.FieldDescription>
		</Field.Field>
	</FormSection>
	<FormSection title={m.inj_claim()}>
		<Field.Field>
			<Field.FieldLabel for="inj-status">{m.inj_status()}</Field.FieldLabel>
			<Choice
				id="inj-status"
				items={claimStatuses.map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.status}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-policy">{m.inj_policy()}</Field.FieldLabel>
			<SearchChoice
				id="inj-policy"
				items={policies.map((p) => ({ value: p.id, label: `${p.insurer} ${p.number}` }))}
				bind:value={form.policy}
			/>
			<Field.FieldDescription>{m.inj_policy_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-claimed">{m.inj_claimed_on()}</Field.FieldLabel>
			<DatePicker id="inj-claimed" bind:value={form.claimed} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="inj-number">{m.inj_number()}</Field.FieldLabel>
			<Input id="inj-number" maxlength={100} bind:value={form.number} />
		</Field.Field>
		<Field.Field class="md:col-span-2">
			<Field.FieldLabel for="inj-note">{m.inj_note()}</Field.FieldLabel>
			<Textarea id="inj-note" rows={3} maxlength={5000} bind:value={form.note} />
		</Field.Field>
	</FormSection>
	{@render children?.()}
</FormPage>
