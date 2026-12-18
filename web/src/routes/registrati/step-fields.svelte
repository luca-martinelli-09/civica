<script lang="ts">
	import RichText from '#lib/components/app/rich-text.svelte';
	import CalculatorIcon from '@lucide/svelte/icons/calculator';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { countries, flag } from '#lib/countries.js';
	import { m } from '#lib/paraglide/messages.js';
	import { signupFields } from '#lib/signup-labels.js';
	import type { SignupForm, SignupStep } from '#lib/signup.js';

	/** Le voci di uno step della registrazione: dati anagrafici, campi dell'ente, consensi e testi. */
	let {
		step,
		form = $bindable(),
		manyEntities,
		signup = true
	}: {
		step: SignupStep;
		form: SignupForm;
		/** Le informative sono di più entità: di ognuna si scrive il nome. */
		manyEntities: boolean;
		/** Nella registrazione l'email è quella dell'accesso: lo si spiega. */
		signup?: boolean;
	} = $props();

	const countryList = countries().map((c) => ({
		value: c.code,
		label: `${flag(c.code)} ${c.name}`,
		keywords: c.code
	}));
	const half = ['first_name', 'last_name', 'sex', 'birth_date', 'birth_place', 'birth_country'];
	const mark = (label: string, required: boolean) => (required ? `${label} *` : label);

	let places = $state<string[]>([]);
	let placeTimer: ReturnType<typeof setTimeout> | undefined;
	function suggestPlaces() {
		clearTimeout(placeTimer);
		placeTimer = setTimeout(async () => {
			const q = form.person.birth_place.trim();
			// sono solo suggerimenti: se non arrivano si scrive lo stesso
			places =
				q.length < 2
					? []
					: await api<string[]>(`/public/places?${new URLSearchParams({ q })}`).catch(() => []);
		}, 150);
	}

	// il codice fiscale si chiede prima dei dati di nascita: «Calcola» li chiede in una finestra, e
	// gli step dopo li trovano già scritti
	let computing = $state(false);
	let taxError = $state<string | null>(null);
	async function computeTaxCode() {
		taxError = null;
		const p = form.person;
		try {
			const res = await api<Schemas['ComputedTaxCode']>('/public/tax-code', {
				method: 'POST',
				body: {
					first_name: p.first_name,
					last_name: p.last_name,
					birth_date: p.birth_date || null,
					sex: (p.sex || null) as Schemas['Sex'] | null,
					birth_place: p.birth_place.trim() || null,
					birth_country: p.birth_country || null
				} satisfies Schemas['TaxCodeRequest']
			});
			p.tax_code = res.tax_code;
			computing = false;
		} catch (e) {
			taxError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	let reading = $state<Schemas['SignupNotice'] | null>(null);
	let open = $state(false);
</script>

{#snippet birth(field: 'sex' | 'birth_date' | 'birth_place', id: string)}
	{#if field === 'sex'}
		<Choice
			{id}
			items={[
				{ value: '', label: '—' },
				{ value: 'F', label: m.person_sex_f() },
				{ value: 'M', label: m.person_sex_m() }
			]}
			bind:value={form.person.sex}
		/>
	{:else if field === 'birth_date'}
		<DatePicker birth {id} bind:value={form.person.birth_date} />
	{:else}
		<Input
			{id}
			list="{id}-list"
			autocomplete="off"
			bind:value={form.person.birth_place}
			oninput={suggestPlaces}
		/>
		<datalist id="{id}-list">
			{#each places as place (place)}<option value={place}></option>{/each}
		</datalist>
	{/if}
{/snippet}

<Field.FieldGroup class="grid gap-4 sm:grid-cols-6">
	{#each step.items as item, i (i)}
		{#if item.type === 'text'}
			<div class="rounded-lg bg-muted p-3 text-sm sm:col-span-6">
				{#if item.title}<h3 class="mb-1 font-medium">{item.title}</h3>{/if}
				<p class="break-words whitespace-pre-line text-muted-foreground">{item.body}</p>
			</div>
		{:else if item.type === 'custom'}
			{@const f = item.definition}
			<div class="sm:col-span-6">
				<CustomFieldInputs
					fields={[{ ...f, label: mark(f.label, f.required && f.type !== 'boolean') }]}
					lists={f.option_list_id ? [{ id: f.option_list_id, items: f.options }] : []}
					bind:form={form.custom}
				/>
			</div>
		{:else if item.type === 'consent'}
			{#each item.notices as n (n.id)}
				<Field.Field
					orientation="horizontal"
					class="flex-wrap sm:col-span-6 [&>[data-field-error]]:basis-full"
				>
					<Checkbox
						id="consent-{n.id}"
						checked={form.consents[n.id] === true}
						onCheckedChange={(on) => (form.consents[n.id] = on)}
					/>
					<Field.FieldContent>
						<Field.FieldLabel for="consent-{n.id}" class="font-normal">
							{mark(n.title, item.required)}
						</Field.FieldLabel>
						{#if manyEntities}<Field.FieldDescription>{n.entity_name}</Field.FieldDescription>{/if}
					</Field.FieldContent>
					<Button
						variant="link"
						size="sm"
						class="-my-1.5 px-1"
						aria-label={m.portal_data_notice_read_of({ title: n.title })}
						onclick={() => ((reading = n), (open = true))}
					>
						{m.safeguarding_read()}
					</Button>
				</Field.Field>
			{/each}
		{:else if item.field === 'address'}
			<Field.FieldSet class="sm:col-span-6">
				<Field.FieldLegend variant="label">{signupFields.address()}</Field.FieldLegend>
				<Field.FieldGroup class="grid gap-4 sm:grid-cols-6">
					<Field.Field class="sm:col-span-6">
						<Field.FieldLabel for="street"
							>{mark(m.person_street(), item.required)}</Field.FieldLabel
						>
						<Input id="street" autocomplete="street-address" bind:value={form.person.street} />
					</Field.Field>
					<Field.Field class="sm:col-span-2">
						<Field.FieldLabel for="postal_code">
							{mark(m.person_postal_code(), item.required)}
						</Field.FieldLabel>
						<Input
							id="postal_code"
							autocomplete="postal-code"
							inputmode="numeric"
							bind:value={form.person.postal_code}
						/>
					</Field.Field>
					<Field.Field class="sm:col-span-4">
						<Field.FieldLabel for="city">{mark(m.people_city(), item.required)}</Field.FieldLabel>
						<Input id="city" autocomplete="address-level2" bind:value={form.person.city} />
					</Field.Field>
					<Field.Field class="sm:col-span-2">
						<Field.FieldLabel for="province">{m.person_province()}</Field.FieldLabel>
						<Input
							id="province"
							class="uppercase"
							maxlength={2}
							bind:value={form.person.province}
						/>
					</Field.Field>
					<Field.Field class="sm:col-span-4">
						<Field.FieldLabel for="country">{m.person_country()}</Field.FieldLabel>
						<SearchChoice
							id="country"
							items={countryList}
							clearable={false}
							bind:value={form.person.country}
						/>
					</Field.Field>
				</Field.FieldGroup>
			</Field.FieldSet>
		{:else}
			{@const id = item.field}
			<Field.Field class={half.includes(id) ? 'sm:col-span-3' : 'sm:col-span-6'}>
				<Field.FieldLabel for={id}>{mark(signupFields[id](), item.required)}</Field.FieldLabel>
				{#if id === 'first_name'}
					<Input {id} autocomplete="given-name" bind:value={form.person.first_name} />
				{:else if id === 'last_name'}
					<Input {id} autocomplete="family-name" bind:value={form.person.last_name} />
				{:else if id === 'email'}
					<Input {id} type="email" autocomplete="email" bind:value={form.person.email} />
					{#if signup}
						<Field.FieldDescription>
							{m.signup_family_email_hint()}
							{m.signup_family_one_access()}
						</Field.FieldDescription>
					{/if}
				{:else if id === 'phone'}
					<Input {id} type="tel" autocomplete="tel" bind:value={form.person.phone} />
					<Field.FieldDescription>{m.person_phone_hint()}</Field.FieldDescription>
				{:else if id === 'sex' || id === 'birth_date' || id === 'birth_place'}
					{@render birth(id, id)}
				{:else if id === 'birth_country' || id === 'citizenship'}
					<SearchChoice {id} items={countryList} bind:value={form.person[id]} />
				{:else if id === 'tax_code'}
					<div class="flex gap-2">
						<Input
							{id}
							class="font-mono uppercase"
							maxlength={16}
							autocomplete="off"
							bind:value={form.person.tax_code}
						/>
						<Button variant="outline" onclick={() => ((taxError = null), (computing = true))}>
							<CalculatorIcon data-icon="inline-start" />
							{m.person_tax_code_compute()}
						</Button>
					</div>
				{/if}
			</Field.Field>
		{/if}
	{/each}
</Field.FieldGroup>

<Dialog.Root bind:open>
	<Dialog.Content class="flex max-h-[90svh] flex-col sm:max-w-4xl">
		<Dialog.Header>
			<Dialog.Title>{reading?.title}</Dialog.Title>
			<Dialog.Description>
				{reading?.entity_name} · {m.portal_data_notice_current({ version: reading?.version ?? '' })}
			</Dialog.Description>
		</Dialog.Header>
		<div class="-mx-6 min-h-0 flex-1 overflow-y-auto overscroll-contain px-6">
			<RichText html={reading?.body ?? ''} />
		</div>
		<Dialog.Footer>
			<Button variant="outline" onclick={() => (open = false)}>{m.close()}</Button>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={computing}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto">
		<form
			class="flex flex-col gap-4"
			onsubmit={(e) => {
				e.preventDefault();
				computeTaxCode();
			}}
		>
			<Dialog.Header>
				<Dialog.Title>{m.signup_family_compute_title()}</Dialog.Title>
				<Dialog.Description>{m.signup_family_compute_hint()}</Dialog.Description>
			</Dialog.Header>
			{#if taxError}<ErrorAlert message={taxError} />{/if}
			<Field.FieldGroup class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="calc-first">{m.person_first_name()}</Field.FieldLabel>
					<Input id="calc-first" required bind:value={form.person.first_name} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="calc-last">{m.person_last_name()}</Field.FieldLabel>
					<Input id="calc-last" required bind:value={form.person.last_name} />
				</Field.Field>
				{#each ['birth_date', 'sex', 'birth_place'] as const as field (field)}
					<Field.Field>
						<Field.FieldLabel for="calc-{field}">{signupFields[field]()}</Field.FieldLabel>
						{@render birth(field, `calc-${field}`)}
					</Field.Field>
				{/each}
				<Field.Field>
					<Field.FieldLabel for="calc-country">{m.person_birth_country()}</Field.FieldLabel>
					<SearchChoice
						id="calc-country"
						items={countryList}
						bind:value={form.person.birth_country}
					/>
				</Field.Field>
			</Field.FieldGroup>
			<Dialog.Footer>
				<Button variant="ghost" onclick={() => (computing = false)}>{m.cancel()}</Button>
				<Button type="submit">{m.person_tax_code_compute()}</Button>
			</Dialog.Footer>
		</form>
	</Dialog.Content>
</Dialog.Root>
