<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { invalidateAll } from '$app/navigation';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { toast } from '#lib/toast.svelte.js';
	import { saveProfile } from './profile.js';

	/** Email e telefono principali e gli altri recapiti: si aggiungono, cambiano, tolgono e promuovono. */
	let { profile: p }: { profile: Schemas['PortalProfile'] } = $props();
	const base = $derived(`/portal/people/${p.person.id}/contact-points`);

	const kinds: Record<string, () => string> = {
		email: m.contacts_kind_email,
		phone: m.contacts_kind_phone,
		pec: m.contacts_kind_pec,
		website: m.contacts_kind_website,
		social: m.contacts_kind_social,
		other: m.contacts_kind_other
	};

	let mainOpen = $state(false);
	let main = $state({ email: '', phone: '' });
	function editMain() {
		main = { email: p.email ?? '', phone: p.phone ?? '' };
		mainOpen = true;
	}

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state({ kind: 'phone', value: '', label: '' });
	function edit(c?: Schemas['ContactPoint']) {
		editing = c?.id ?? null;
		form = { kind: c?.kind ?? 'phone', value: c?.value ?? '', label: c?.label ?? '' };
		open = true;
	}
	const save = () => {
		const body = {
			kind: form.kind,
			value: form.value,
			label: form.label || null
		} satisfies Schemas['PortalContactPointInput'];
		return editing
			? api(`${base}/${editing}`, { method: 'PUT', body })
			: api(base, { method: 'POST', body });
	};
	async function makePrimary(c: Schemas['ContactPoint']) {
		try {
			await api(`${base}/${c.id}/primary`, { method: 'POST' });
			toast(m.done());
			await invalidateAll();
		} catch (e) {
			toast(e instanceof Error ? e.message : m.error_internal());
		}
	}
</script>

{#snippet row(kind: string, value: string, note?: string | null)}
	<span class="flex min-w-0 flex-1 flex-col">
		<span class="text-sm text-muted-foreground">{kinds[kind]?.() ?? kind}</span>
		<span class="font-medium break-all">{value}</span>
		{#if note}<span class="text-xs text-muted-foreground">{note}</span>{/if}
	</span>
{/snippet}

<PageSection title={m.person_section_contacts()}>
	{#snippet action()}
		{#if p.editable}
			<Button variant="outline" size="sm" onclick={() => edit()}>
				<PlusIcon data-icon="inline-start" />
				{m.contacts_point_add()}
			</Button>
		{/if}
	{/snippet}
	<ul class="-my-2 flex flex-col divide-y">
		<li class="flex min-h-14 items-center gap-3 py-2">
			{@render row('email', p.email ?? '—', p.email ? m.contacts_primary() : null)}
		</li>
		<li class="flex min-h-14 items-center gap-3 py-2">
			{@render row('phone', p.phone ?? '—', p.phone ? m.contacts_primary() : null)}
		</li>
		{#each p.contact_points as c (c.id)}
			<li class="flex min-h-14 items-center gap-3 py-2">
				{@render row(c.kind, c.value, c.label)}
				{#if p.editable}
					<RowMenu
						name={c.value}
						actions={[
							{ label: m.edit(), onselect: () => edit(c) },
							...(c.kind === 'email' || c.kind === 'phone'
								? [{ label: m.portal_data_make_primary(), onselect: () => makePrimary(c) }]
								: [])
						]}
						remove={{ run: () => api(`${base}/${c.id}`, { method: 'DELETE' }) }}
					/>
				{/if}
			</li>
		{/each}
	</ul>
	{#if p.editable}
		<Button variant="outline" class="self-start" onclick={editMain}>
			<PencilIcon data-icon="inline-start" />
			{m.portal_data_main_edit()}
		</Button>
	{/if}
</PageSection>

<FormDialog
	bind:open={mainOpen}
	title={m.portal_data_main_edit()}
	description={p.person.relation === 'self' ? m.portal_data_main_hint() : undefined}
	onsubmit={() => saveProfile(p, { email: main.email || null, phone: main.phone || null })}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="dati-email">{m.contacts_kind_email()}</Field.FieldLabel>
			<Input
				id="dati-email"
				name="email"
				type="email"
				autocomplete="email"
				bind:value={main.email}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dati-phone">{m.person_phone()}</Field.FieldLabel>
			<Input id="dati-phone" name="phone" type="tel" autocomplete="tel" bind:value={main.phone} />
			<Field.FieldDescription>{m.person_phone_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open
	title={editing ? m.contacts_point_edit_title() : m.contacts_point_add()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="dati-cp-kind">{m.contacts_point_kind()}</Field.FieldLabel>
			<Choice
				id="dati-cp-kind"
				items={Object.entries(kinds).map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dati-cp-value">{m.contacts_point_value()}</Field.FieldLabel>
			<Input id="dati-cp-value" name="value" required bind:value={form.value} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dati-cp-label">{m.contacts_point_label()}</Field.FieldLabel>
			<Input
				id="dati-cp-label"
				placeholder={m.contacts_point_label_hint()}
				bind:value={form.label}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
