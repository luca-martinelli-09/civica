<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import RichTextEditor from '#lib/components/app/rich-text-editor.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { kindName } from '#lib/notices.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Un'informativa nuova, anche come nuova versione di un'altra (`from`), o la modifica di una
	 * bozza (`notice`).
	 */
	let {
		notice = null,
		from = null,
		entity,
		kinds
	}: {
		notice?: Schemas['Notice'] | null;
		from?: Schemas['Notice'] | null;
		entity: string;
		kinds: Schemas['ConsentKind'][];
	} = $props();

	// svelte-ignore state_referenced_locally
	const start = notice ?? from;
	// svelte-ignore state_referenced_locally
	let form = $state({
		kind: start?.kind ?? kinds.find((k) => !k.archived)?.code ?? 'privacy',
		version: notice?.version ?? (from ? '' : String(new Date().getFullYear())),
		locale: start?.locale ?? 'it',
		title: start?.title ?? '',
		body: start?.body ?? '',
		// vuoto: fino ai 18 anni decide il tutore
		self_consent_age: (start ? (start.self_consent_age ?? null) : 14) as number | null,
		guardian_signature_rule: start?.guardian_signature_rule ?? 'one'
	});
	const list = $derived(`${resolve('/(app)/impostazioni/informative')}?entita=${entity}`);

	async function save() {
		const body = {
			...form,
			legal_entity_id: entity,
			self_consent_age: form.self_consent_age ?? null
		} satisfies Schemas['NoticeInput'];
		if (notice) return api(`/notices/${notice.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['NoticeSaved']>('/notices', { method: 'POST', body });
		await goto(resolve('/(app)/impostazioni/informative/[id]', { id }), { replaceState: true });
	}
</script>

<FormPage
	value={form}
	title={notice ? notice.title : from ? m.notices_new_version() : m.notices_new()}
	crumbs={[{ label: m.notices_title(), href: list }]}
	cancelHref={notice ? undefined : list}
	onsubmit={save}
>
	<FormSection title={m.notices_body()} columns={1}>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="notice-kind">{m.cards_kind()}</Field.FieldLabel>
				<Choice
					id="notice-kind"
					items={kinds
						.filter((k) => !k.archived || k.code === form.kind)
						.map((k) => ({ value: k.code, label: kindName(kinds, k.code) }))}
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
			<RichTextEditor id="notice-body" label={m.notices_body()} bind:value={form.body} />
			<Field.FieldDescription>{m.notices_body_hint()}</Field.FieldDescription>
		</Field.Field>
	</FormSection>
	<FormSection title={m.notices_section_consent()}>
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
	</FormSection>
</FormPage>
