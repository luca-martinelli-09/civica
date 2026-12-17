<script lang="ts">
	import { today as todayIso } from '#lib/format.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Una lezione fuori calendario: senza orario dell'offerta né assegnazione. Dopo il salvataggio
	 * si apre la lezione per registrarla.
	 */
	let { open = $bindable(false) }: { open?: boolean } = $props();

	let offers = $state<Schemas['Offer'][]>([]);
	let individual = $state<string[]>([]);
	let pupils = $state<Schemas['Enrollment'][]>([]);
	let form = $state({ offer: '', pupil: '', day: '', time: '16:00', minutes: 60 });
	let staff = $state<Schemas['PersonRow'] | null>(null);
	let loadError = $state<string | null>(null);
	const failed = (e: unknown) =>
		(loadError = e instanceof ApiError ? e.message : m.error_internal());

	$effect(() => {
		if (!open) return;
		form = {
			offer: '',
			pupil: '',
			day: todayIso(),
			time: '16:00',
			minutes: 60
		};
		staff = null;
		pupils = [];
		loadError = null;
		Promise.all([api<Schemas['Offer'][]>('/offers'), api<Schemas['OfferType'][]>('/offer-types')])
			.then(([o, t]) => {
				offers = o.filter((x) => x.status === 'published');
				individual = t.filter((x) => x.delivery === 'individual').map((x) => x.id);
			})
			.catch(failed);
	});
	const isIndividual = $derived(
		individual.includes(offers.find((o) => o.id === form.offer)?.offer_type_id ?? '')
	);

	async function pick(offer: string) {
		form.pupil = '';
		pupils = [];
		if (!offer) return;
		try {
			pupils = (await api<Schemas['Enrollment'][]>(`/offers/${offer}/enrollments`)).filter((e) =>
				['active', 'trial', 'suspended'].includes(e.status)
			);
		} catch (e) {
			failed(e);
		}
	}

	async function save() {
		if (!form.offer) throw new UserError(m.extra_pick_offer());
		const saved = await api<Schemas['Saved']>(`/offers/${form.offer}/occurrences`, {
			method: 'POST',
			body: {
				starts_at: `${form.day}T${form.time}:00`,
				duration_minutes: form.minutes,
				staff_person_id: staff?.id ?? null,
				enrollment_id: form.pupil || null
			} satisfies Schemas['ExtraInput']
		});
		await goto(resolve('/(app)/registro/[id]', { id: saved.id }));
	}
</script>

<FormDialog bind:open title={m.extra_title()} description={m.extra_description()} onsubmit={save}>
	{#if loadError}<ErrorAlert message={loadError} />{/if}
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="extra-offer">{m.extra_offer()}</Field.FieldLabel>
			<SearchChoice
				id="extra-offer"
				items={offers.map((o) => ({ value: o.id, label: o.name }))}
				bind:value={form.offer}
				onchange={pick}
			/>
		</Field.Field>
		{#if form.offer}
			<Field.Field>
				<Field.FieldLabel for="extra-pupil">
					{isIndividual ? m.extra_pupil() : m.extra_pupil_optional()}
				</Field.FieldLabel>
				<SearchChoice
					id="extra-pupil"
					items={pupils.map((e) => ({ value: e.id, label: `${e.last_name} ${e.first_name}` }))}
					bind:value={form.pupil}
				/>
				{#if !isIndividual}<Field.FieldDescription>{m.extra_pupil_hint()}</Field.FieldDescription
					>{/if}
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="extra-day">{m.extra_day()}</Field.FieldLabel>
				<DatePicker id="extra-day" required bind:value={form.day} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="extra-time">{m.schedules_time()}</Field.FieldLabel>
				<Input id="extra-time" type="time" required bind:value={form.time} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="extra-minutes">{m.schedules_minutes()}</Field.FieldLabel>
				<Input
					id="extra-minutes"
					type="number"
					min="5"
					max="600"
					required
					bind:value={form.minutes}
				/>
			</Field.Field>
		</div>
		{#if page.data.me?.permissions.includes('occurrence.record')}
			<PersonPicker id="extra-staff" teacher label={m.schedules_staff()} bind:person={staff} />
			<Field.FieldDescription>{m.extra_staff_hint()}</Field.FieldDescription>
		{/if}
	</Field.FieldGroup>
</FormDialog>
