<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FilesCard from '#lib/components/app/files-card.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import InjuryForm from '#lib/components/injuries/injury-form.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Un infortunio: i dati, la denuncia e gli allegati. */
	let { data }: PageProps = $props();
	const i = $derived(data.injury);
	const title = $derived(m.inj_one({ date: date(i.occurred_on) }));
	const save = (body: Schemas['InjuryInput']) => api(`/injuries/${i.id}`, { method: 'PUT', body });
	let removing = $state(false);
	async function remove() {
		await api(`/injuries/${i.id}`, { method: 'DELETE' });
		await goto(resolve('/(app)/infortuni'));
	}
</script>

<svelte:head><title>{title} · {i.person_name} · {data.site.name}</title></svelte:head>

{#snippet removeButton()}
	<Button variant="ghost" onclick={() => (removing = true)}>{m.delete()}</Button>
{/snippet}

<InjuryForm
	{title}
	injury={i}
	offers={data.offers}
	policies={data.policies}
	onsubmit={save}
	extra={removeButton}
>
	<FilesCard
		title={m.inj_files()}
		hint={m.inj_files_hint()}
		empty={m.inj_files_empty()}
		upload={`/injuries/${i.id}/files`}
		path="/injury-files"
		files={data.files}
	/>
</InjuryForm>

<FormDialog
	bind:open={removing}
	destructive
	submitLabel={m.delete()}
	title={m.row_delete_title({ name: title })}
	description={m.inj_delete_hint()}
	onsubmit={remove}
/>
