<script lang="ts">
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** La modifica di un ente dalla console: il nome. L'indirizzo non cambia (link e domini). */
	let { data }: PageProps = $props();
	const t = untrack(() => data.tenant);
	let form = $state<Schemas['TenantUpdate']>({ name: t.name });
	const back = resolve('/console/(area)/enti/[id]', { id: t.id });
</script>

<svelte:head><title>{m.console_edit()} · {t.name} · {m.console_title()}</title></svelte:head>

<FormPage
	value={form}
	title={m.console_edit_tenant()}
	crumbs={[
		{ label: m.console_nav_tenants(), href: resolve('/console/(area)') },
		{ label: t.name, href: back }
	]}
	cancelHref={back}
	doneHref={back}
	onsubmit={() => api(`/platform/tenants/${t.id}`, { method: 'PUT', body: form })}
>
	<FormSection title={m.console_tenant_data()}>
		<Field.Field>
			<Field.FieldLabel for="t-name">{m.signup_name()}</Field.FieldLabel>
			<Input id="t-name" name="name" required maxlength={200} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="t-slug">{m.signup_slug()}</Field.FieldLabel>
			<Input id="t-slug" value={t.slug} disabled />
			<Field.FieldDescription>{m.console_slug_fixed()}</Field.FieldDescription>
		</Field.Field>
	</FormSection>
</FormPage>
