<script lang="ts">
	import CalculatorIcon from '@lucide/svelte/icons/calculator';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import CustomFieldInputs from '#lib/components/app/custom-field-inputs.svelte';
	import { changedValues } from '#lib/components/party/custom-field-sections.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { countries, flag } from '#lib/countries.js';
	import { portalLists } from '#lib/custom-fields.js';
	import { m } from '#lib/paraglide/messages.js';
	import { saveProfile } from '../profile.js';
	import type { PageProps } from './$types';

	/**
	 * Modifica dei dati di una persona della famiglia (anagrafica, email e telefono principali,
	 * residenza, campi personalizzati che la famiglia cambia) in un'unica pagina, come la scheda della persona nel back-office: sezioni in card,
	 * paesi con la bandierina, Annulla e Salva in fondo.
	 */
	let { data }: PageProps = $props();
	const p = $derived(data.profile);
	const self = $derived(p.person.relation === 'self');
	const name = $derived(`${p.person.first_name} ${p.person.last_name}`);
	const back = $derived(`${resolve('/portale/dati')}?persona=${p.person.id}`);

	const text = (v: string | null | undefined) => v ?? '';
	const orNull = (v: string) => (v.trim() === '' ? null : v.trim());
	// svelte-ignore state_referenced_locally
	let form = $state({
		first_name: p.person.first_name,
		last_name: p.person.last_name,
		tax_code: text(p.tax_code),
		birth_date: text(p.birth_date),
		sex: text(p.sex),
		birth_place: text(p.birth_place),
		birth_country: text(p.birth_country),
		citizenship: text(p.citizenship),
		email: text(p.email),
		phone: text(p.phone),
		street: text(p.street),
		postal_code: text(p.postal_code),
		city: text(p.city),
		province: text(p.province),
		country: p.country || 'IT'
	});

	// i gruppi con almeno un campo da cambiare; gli altri campi del gruppo restano disabilitati
	const groups = $derived(data.custom.groups.filter((g) => g.fields.some((f) => f.editable)));
	const lists = $derived(portalLists(data.custom.groups));
	// svelte-ignore state_referenced_locally
	let custom = $state<Record<string, unknown>>({ ...data.custom.values });

	const countryList = countries().map((c) => ({
		value: c.code,
		label: `${flag(c.code)} ${c.name}`,
		keywords: c.code
	}));

	// come nel gestionale: i comuni suggeriti mentre si scrive il luogo di nascita, e il codice
	// fiscale calcolato dai dati di nascita
	let places = $state<string[]>([]);
	let placeTimer: ReturnType<typeof setTimeout> | undefined;
	let taxError = $state<string | null>(null);
	function suggestPlaces() {
		clearTimeout(placeTimer);
		placeTimer = setTimeout(async () => {
			const q = form.birth_place.trim();
			places = q.length < 2 ? [] : await api<string[]>(`/places?${new URLSearchParams({ q })}`);
		}, 150);
	}
	async function computeTaxCode() {
		taxError = null;
		try {
			const res = await api<Schemas['ComputedTaxCode']>('/tax-code', {
				method: 'POST',
				body: {
					first_name: form.first_name,
					last_name: form.last_name,
					birth_date: form.birth_date || null,
					sex: (form.sex || null) as Schemas['Sex'] | null,
					birth_place: orNull(form.birth_place),
					birth_country: form.birth_country || null
				} satisfies Schemas['TaxCodeRequest']
			});
			form.tax_code = res.tax_code;
		} catch (e) {
			taxError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	async function save() {
		await saveProfile(p, {
			first_name: form.first_name.trim(),
			last_name: form.last_name.trim(),
			tax_code: orNull(form.tax_code.toUpperCase()),
			birth_date: form.birth_date || null,
			sex: (form.sex || null) as Schemas['Sex'] | null,
			birth_place: orNull(form.birth_place),
			birth_country: form.birth_country || null,
			citizenship: form.citizenship || null,
			email: orNull(form.email),
			phone: orNull(form.phone),
			street: orNull(form.street),
			postal_code: orNull(form.postal_code),
			city: orNull(form.city),
			province: orNull(form.province.toUpperCase()),
			country: form.country
		});
		const values = changedValues(custom, data.custom.values);
		if (Object.keys(values).length)
			await api(`/portal/people/${p.person.id}/custom`, {
				method: 'PUT',
				body: { values } satisfies Schemas['CustomUpdate']
			});
	}
</script>

<svelte:head><title>{m.portal_data_edit()} · {data.site.name}</title></svelte:head>

<FormPage
	title={m.person_edit({ name })}
	current={m.portal_data_edit()}
	crumbs={[
		{ label: m.portal_nav_profile(), href: resolve('/portale/profilo') },
		{ label: m.portal_data_title(), href: back }
	]}
	value={{ form, custom }}
	onsubmit={save}
>
	<FormSection title={m.portal_data_identity()} columns={1}>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="first_name">{m.person_first_name()}</Field.FieldLabel>
				<Input
					id="first_name"
					name="first_name"
					required
					autocomplete={self ? 'given-name' : 'off'}
					bind:value={form.first_name}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="last_name">{m.person_last_name()}</Field.FieldLabel>
				<Input
					id="last_name"
					name="last_name"
					required
					autocomplete={self ? 'family-name' : 'off'}
					bind:value={form.last_name}
				/>
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="tax_code">{m.people_tax_code()}</Field.FieldLabel>
				<div class="flex gap-2">
					<Input
						id="tax_code"
						name="tax_code"
						class="font-mono uppercase"
						maxlength={16}
						autocomplete="off"
						bind:value={form.tax_code}
					/>
					<Button variant="outline" onclick={computeTaxCode}>
						<CalculatorIcon data-icon="inline-start" />
						{m.person_tax_code_compute()}
					</Button>
				</div>
				{#if taxError}
					<Field.FieldError>{taxError}</Field.FieldError>
				{:else}
					<Field.FieldDescription>{m.person_tax_code_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_date">{m.person_birth_date()}</Field.FieldLabel>
				<DatePicker birth id="birth_date" bind:value={form.birth_date} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="sex">{m.person_sex()}</Field.FieldLabel>
				<Choice
					id="sex"
					items={[
						{ value: '', label: '—' },
						{ value: 'F', label: m.person_sex_f() },
						{ value: 'M', label: m.person_sex_m() }
					]}
					bind:value={form.sex}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_place">{m.person_birth_place()}</Field.FieldLabel>
				<Input
					id="birth_place"
					name="birth_place"
					list="birth-places"
					autocomplete="off"
					bind:value={form.birth_place}
					oninput={suggestPlaces}
				/>
				<datalist id="birth-places">
					{#each places as place (place)}<option value={place}></option>{/each}
				</datalist>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="birth_country">{m.person_birth_country()}</Field.FieldLabel>
				<SearchChoice id="birth_country" items={countryList} bind:value={form.birth_country} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="citizenship">{m.person_citizenship()}</Field.FieldLabel>
				<SearchChoice id="citizenship" items={countryList} bind:value={form.citizenship} />
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	<FormSection
		title={m.person_section_contacts()}
		description={self ? m.portal_data_main_hint() : undefined}
		columns={1}
	>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="email">{m.contacts_kind_email()}</Field.FieldLabel>
				<Input id="email" name="email" type="email" autocomplete="email" bind:value={form.email} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="phone">{m.person_phone()}</Field.FieldLabel>
				<Input id="phone" name="phone" type="tel" autocomplete="tel" bind:value={form.phone} />
				<Field.FieldDescription>{m.person_phone_hint()}</Field.FieldDescription>
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	<FormSection title={m.person_section_address()} columns={1}>
		<Field.FieldGroup class="grid gap-4 md:grid-cols-6">
			<Field.Field class="md:col-span-6">
				<Field.FieldLabel for="street">{m.person_street()}</Field.FieldLabel>
				<Input id="street" name="street" autocomplete="street-address" bind:value={form.street} />
			</Field.Field>
			<Field.Field class="md:col-span-2">
				<Field.FieldLabel for="postal_code">{m.person_postal_code()}</Field.FieldLabel>
				<Input
					id="postal_code"
					name="postal_code"
					autocomplete="postal-code"
					inputmode="numeric"
					bind:value={form.postal_code}
				/>
			</Field.Field>
			<Field.Field class="md:col-span-3">
				<Field.FieldLabel for="city">{m.people_city()}</Field.FieldLabel>
				<Input id="city" name="city" autocomplete="address-level2" bind:value={form.city} />
			</Field.Field>
			<Field.Field class="md:col-span-1">
				<Field.FieldLabel for="province">{m.person_province()}</Field.FieldLabel>
				<Input
					id="province"
					name="province"
					class="uppercase"
					maxlength={2}
					bind:value={form.province}
				/>
			</Field.Field>
			<Field.Field class="md:col-span-6">
				<Field.FieldLabel for="country">{m.person_country()}</Field.FieldLabel>
				<SearchChoice
					id="country"
					items={countryList}
					clearable={false}
					bind:value={form.country}
				/>
			</Field.Field>
		</Field.FieldGroup>
	</FormSection>

	{#each groups as g (g.id)}
		<FormSection title={g.name} columns={1}>
			<CustomFieldInputs fields={g.fields} {lists} bind:form={custom} prefix="cf-{g.id}" />
		</FormSection>
	{/each}
</FormPage>
