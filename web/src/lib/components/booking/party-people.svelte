<script lang="ts">
	import { untrack } from 'svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import AnswerInput from '#lib/components/participation/answer-input.svelte';
	import { fit, GUEST, MEMBER, type Companion } from '#lib/booking-people.js';
	import type { Answers, ParticipationForm } from '#lib/participation.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Chi partecipa, persona per persona, dopo «Quante persone»: la prima è chi prenota, le altre
	 * sono ospiti, familiari (`family`) o, con `members`, soci dell'ente col numero di tessera e il
	 * cognome (per la quota divisa). Nome e cognome si chiedono solo se il modulo dello spazio li
	 * vuole; i campi dell'ordine vengono in fondo. Senza soci né nomi da chiedere non mostra le
	 * persone, solo i campi dell'ordine. Con `part` solo le persone (`people`) o solo i campi
	 * dell'ordine (`order`), per metterli in due passi.
	 */
	let {
		id,
		form,
		party,
		booker = $bindable(),
		bookerId = '',
		editableBooker = false,
		family = [],
		members = false,
		companions = $bindable([]),
		answers = $bindable({}),
		part = 'all'
	}: {
		id: string;
		form: ParticipationForm;
		party: number;
		/** Chi prenota: nome per mostrarlo e per il modulo, e le sue risposte. */
		booker: { first: string; last: string; answers: Answers };
		/** La persona del portale che prenota, da non proporre fra i familiari. */
		bookerId?: string;
		/** Nome e cognome della prima persona si possono cambiare (pagina pubblica). */
		editableBooker?: boolean;
		family?: { id: string; first_name: string; last_name: string }[];
		members?: boolean;
		companions: Companion[];
		/** Le risposte ai campi dell'ordine (non di una persona). */
		answers: Answers;
		part?: 'all' | 'people' | 'order';
	} = $props();

	$effect(() => {
		const n = party;
		untrack(() => (companions = fit(companions, n)));
	});
	// chi diventa chi prenota non può essere anche fra gli altri
	$effect(() => {
		const me = bookerId;
		untrack(() => companions.filter((c) => c.who === me).forEach((c) => (c.who = GUEST)));
	});

	const names = $derived(form.attendees);
	const each = $derived(form.fields.filter((f) => f.scope === 'attendee'));
	const order = $derived(form.fields.filter((f) => (f.scope ?? 'order') === 'order'));
	const relatives = $derived(family.filter((p) => p.id !== bookerId));
	const listed = $derived(members || names);
	const items = (i: number) => [
		{ value: GUEST, label: m.booking_person_guest() },
		...relatives.map((p) => ({
			value: p.id,
			label: `${p.first_name} ${p.last_name}`,
			group: m.booking_person_family(),
			disabled: companions.some((c, j) => j !== i && c.who === p.id)
		})),
		...(members ? [{ value: MEMBER, label: m.booking_person_member() }] : [])
	];
	const choosing = $derived(members || relatives.length > 0);
	const bookerName = $derived(
		[booker.first, booker.last].filter(Boolean).join(' ') || m.booking_person_you()
	);
</script>

{#snippet badge(n: number)}
	<span
		class="flex size-6 shrink-0 items-center justify-center rounded-full bg-muted text-xs font-semibold tabular-nums"
		aria-hidden="true">{n}</span
	>
{/snippet}

{#if listed && part !== 'order'}
	<Field.FieldSet>
		<Field.FieldLegend variant="label">{m.booking_people()}</Field.FieldLegend>
		{#if members && party > 1}
			<Field.FieldDescription>{m.booking_people_hint()}</Field.FieldDescription>
		{/if}
		<ol class="flex flex-col gap-3">
			<li class="flex flex-col gap-3 rounded-lg border p-3">
				<p class="flex items-center gap-2">
					{@render badge(1)}
					<span class="sr-only">{m.booking_person_n({ n: 1 })}:</span>
					<span class="font-medium">{bookerName}</span>
					<span class="text-sm text-muted-foreground">{m.booking_person_booker()}</span>
				</p>
				{#if names && editableBooker}
					<div class="grid gap-3 sm:grid-cols-2">
						<Field.Field>
							<Field.FieldLabel for="{id}-0-first">{m.pform_first_name()} *</Field.FieldLabel>
							<Input id="{id}-0-first" required autocomplete="off" bind:value={booker.first} />
						</Field.Field>
						<Field.Field>
							<Field.FieldLabel for="{id}-0-last">{m.pform_last_name()} *</Field.FieldLabel>
							<Input id="{id}-0-last" required autocomplete="off" bind:value={booker.last} />
						</Field.Field>
					</div>
				{/if}
				{#if names}
					{#each each as f (f.key)}
						<AnswerInput field={f} bind:answers={booker.answers} id="{id}-0-{f.key}" />
					{/each}
				{/if}
			</li>
			{#each companions as c, i (i)}
				{@const n = i + 2}
				<li class="flex flex-col gap-3 rounded-lg border p-3">
					{#if choosing}
						<div class="flex items-center gap-2">
							{@render badge(n)}
							<Choice
								id="{id}-{n}-who"
								aria-label="{m.booking_person_n({ n })}: {m.booking_person_is()}"
								items={items(i)}
								bind:value={c.who}
							/>
						</div>
					{:else}
						<p class="flex items-center gap-2">
							{@render badge(n)}
							<span class="font-medium">{m.booking_person_n({ n })}</span>
						</p>
					{/if}
					{#if c.who === MEMBER}
						<div class="grid gap-3 sm:grid-cols-[8rem_1fr]">
							<Field.Field>
								<Field.FieldLabel for="{id}-{n}-number"
									>{m.booking_mate_number()} *</Field.FieldLabel
								>
								<Input
									id="{id}-{n}-number"
									type="number"
									inputmode="numeric"
									min="1"
									required
									bind:value={c.number}
								/>
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="{id}-{n}-last">{m.booking_mate_last()} *</Field.FieldLabel>
								<Input id="{id}-{n}-last" required autocomplete="off" bind:value={c.last} />
							</Field.Field>
						</div>
					{/if}
					{#if names && (c.who === GUEST || c.who === MEMBER)}
						<div class="grid gap-3 sm:grid-cols-2">
							<Field.Field>
								<Field.FieldLabel for="{id}-{n}-first">{m.pform_first_name()} *</Field.FieldLabel>
								<Input id="{id}-{n}-first" required autocomplete="off" bind:value={c.first} />
							</Field.Field>
							{#if c.who === GUEST}
								<Field.Field>
									<Field.FieldLabel for="{id}-{n}-guest-last"
										>{m.pform_last_name()} *</Field.FieldLabel
									>
									<Input id="{id}-{n}-guest-last" required autocomplete="off" bind:value={c.last} />
								</Field.Field>
							{/if}
						</div>
					{/if}
					{#if names}
						{#each each as f (f.key)}
							<AnswerInput field={f} bind:answers={c.answers} id="{id}-{n}-{f.key}" />
						{/each}
					{/if}
				</li>
			{/each}
		</ol>
	</Field.FieldSet>
{/if}
{#if part !== 'people'}
	{#each order as f (f.key)}
		<AnswerInput field={f} bind:answers id="{id}-{f.key}" />
	{/each}
{/if}
