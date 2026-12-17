<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { reload } from '#lib/reload.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Chi insegna nel corso anche senza calendario: tiene le lezioni del corso, con tutti gli
	 * iscritti fra presenti e assenti, e ne mette l'orario da sé.
	 */
	let {
		offer,
		teachers,
		editable
	}: { offer: string; teachers: Schemas['Teacher'][]; editable: boolean } = $props();

	let picked = $state<Schemas['PersonRow'] | null>(null);
	let error = $state<string | null>(null);

	async function save(ids: string[]) {
		error = null;
		try {
			await api(`/offers/${offer}/teachers`, {
				method: 'PUT',
				body: { person_ids: ids } satisfies Schemas['TeachersInput']
			});
			picked = null;
			await reload();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const without = (id: string) =>
		api(`/offers/${offer}/teachers`, {
			method: 'PUT',
			body: {
				person_ids: teachers.filter((x) => x.person_id !== id).map((x) => x.person_id)
			} satisfies Schemas['TeachersInput']
		});
	const columns: Column<Schemas['Teacher']>[] = [
		{ label: m.teachers_col_name(), cell: nameCell, primary: true }
	];
	$effect(() => {
		if (picked && !teachers.some((t) => t.person_id === picked!.id)) {
			save([...teachers.map((t) => t.person_id), picked.id]);
		}
	});
</script>

{#snippet nameCell(t: Schemas['Teacher'])}{t.name}{/snippet}
{#snippet menu(t: Schemas['Teacher'])}
	<RowMenu
		name={t.name}
		remove={{ run: () => without(t.person_id), label: m.teachers_remove({ name: t.name }) }}
	/>
{/snippet}

<PageSection bare title={m.teachers_title()}>
	{#snippet description()}{m.teachers_hint()}{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		<DataTable
			rows={teachers}
			key={(t) => t.person_id}
			name={(t) => t.name}
			label={m.teachers_title()}
			{columns}
			menu={editable ? menu : undefined}
			empty={{ title: m.teachers_none() }}
		/>
		{#if editable}
			<PersonPicker id="teacher-add" teacher label={m.teachers_add()} bind:person={picked} />
		{/if}
	</div>
</PageSection>
