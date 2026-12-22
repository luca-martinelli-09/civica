<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel } from '#lib/severity.js';
	import { slug } from '#lib/slug.js';
	import { operations, reasons } from '../../checks.js';
	import type { PageProps } from './$types';

	/** Un controllo di coerenza: condizione, parametri, livello e operazioni in cui interviene. */
	let { data }: PageProps = $props();

	const example = '{"field": "person.age", "op": "lt", "value": {"param": "eta"}}';

	// lo stato del modulo nasce dal controllo caricato e poi vive per conto suo
	const c = untrack(() => data.check);
	let codeTouched = $state(!!c);
	let form = $state({
		code: c?.code ?? '',
		name: c?.name ?? '',
		condition: JSON.stringify(c?.condition ?? { all: [] }, null, 2),
		params: JSON.stringify(c?.params ?? {}, null, 2),
		severity: c?.severity ?? 'warn',
		enforce_on: [...(c?.enforce_on ?? [])],
		message: c?.message ?? '',
		active: c?.active ?? true
	});

	function toggle(op: string, on: boolean) {
		form.enforce_on = on ? [...form.enforce_on, op] : form.enforce_on.filter((o) => o !== op);
	}

	const title = $derived(data.check?.name ?? m.checks_new());
	const back = resolve('/(app)/impostazioni/regole');
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.nav_rules(), href: back }
	];
	async function save() {
		let condition: unknown, params: unknown;
		try {
			condition = JSON.parse(form.condition);
			params = JSON.parse(form.params || '{}');
		} catch {
			throw new UserError(m.checks_json_invalid());
		}
		const body = { ...form, condition, params } as Schemas['CheckInput'];
		const id = data.check?.id;
		const res = await fetch(`/api/consistency-checks${id ? `/${id}` : ''}`, {
			method: id ? 'PUT' : 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify(body)
		});
		// la condizione non valida arriva col percorso e il motivo, non nel formato degli errori
		if (res.status === 422) {
			const { error } = (await res.json()) as Schemas['CheckError'];
			throw new UserError(
				m.checks_condition_invalid({
					path: error.path || '—',
					reason: reasons[error.code]?.() ?? error.code
				})
			);
		}
		// il resto come apiRaw: dettaglio e campi, che il modulo mostra sotto ciascun campo
		if (!res.ok) {
			const payload = await res.json().catch(() => null);
			throw new ApiError(
				res.status,
				payload?.error?.code ?? 'internal',
				payload?.error?.detail,
				payload?.error?.fields ?? undefined
			);
		}
		// il controllo nuovo apre la sua pagina, al posto del modulo vuoto
		if (!id) {
			const saved = (await res.json()) as Schemas['CheckSaved'];
			await goto(resolve('/(app)/impostazioni/regole/controlli/[id]', { id: saved.id }), {
				replaceState: true,
				invalidateAll: true
			});
		}
	}
</script>

<svelte:head><title>{title} · {data.site.name}</title></svelte:head>

<FormPage {title} {crumbs} cancelHref={c ? undefined : back} value={form} onsubmit={save}>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="check-name">{m.checks_name()}</Field.FieldLabel>
			<Input
				id="check-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="check-code">{m.checks_code()}</Field.FieldLabel>
			<Input
				id="check-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="check-severity">{m.checks_severity()}</Field.FieldLabel>
			<Choice
				id="check-severity"
				items={['info', 'warn', 'approval', 'block'].map((s) => ({
					value: s,
					label: severityLabel(s)
				}))}
				bind:value={form.severity}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="check-message">{m.checks_message()}</Field.FieldLabel>
			<Input id="check-message" bind:value={form.message} />
			<Field.FieldDescription>{m.checks_message_hint()}</Field.FieldDescription>
		</Field.Field>
		<SwitchField
			id="check-active"
			class="md:col-span-2"
			label={m.checks_active()}
			bind:checked={form.active}
		/>
	</FormSection>

	<FormSection title={m.checks_condition()} columns={1}>
		<Field.Field>
			<Field.FieldLabel for="check-condition">{m.checks_condition()}</Field.FieldLabel>
			<Textarea
				id="check-condition"
				rows={7}
				class="font-mono text-xs"
				spellcheck={false}
				bind:value={form.condition}
			/>
			<Field.FieldDescription>
				{m.checks_condition_hint()} <code class="text-xs">{example}</code>
			</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="check-params">{m.checks_params()}</Field.FieldLabel>
			<Textarea
				id="check-params"
				rows={3}
				class="font-mono text-xs"
				spellcheck={false}
				bind:value={form.params}
			/>
		</Field.Field>
	</FormSection>

	<FormSection title={m.checks_enforce_on()} columns={1}>
		<Field.FieldGroup class="grid gap-3 sm:grid-cols-2">
			{#each Object.entries(operations) as [op, label] (op)}
				<Field.Field orientation="horizontal">
					<Checkbox
						id="check-op-{op}"
						checked={form.enforce_on.includes(op)}
						onCheckedChange={(on) => toggle(op, on)}
					/>
					<Field.FieldLabel for="check-op-{op}" class="font-normal">{label()}</Field.FieldLabel>
				</Field.Field>
			{/each}
		</Field.FieldGroup>
	</FormSection>
</FormPage>
