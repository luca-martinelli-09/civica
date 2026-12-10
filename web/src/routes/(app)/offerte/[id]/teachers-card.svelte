<script lang="ts">
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Chi insegna nel corso anche senza calendario: tiene le lezioni del corso, con tutti gli
	 * iscritti fra presenti e assenti, e ne mette l'orario da sé.
	 */
	let { offer, teachers }: { offer: string; teachers: Schemas['Teacher'][] } = $props();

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
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	$effect(() => {
		if (picked && !teachers.some((t) => t.person_id === picked!.id)) {
			save([...teachers.map((t) => t.person_id), picked.id]);
		}
	});
</script>

<PageSection title={m.teachers_title()}>
	{#snippet description()}{m.teachers_hint()}{/snippet}
	<div class="flex flex-col gap-3">
		{#if error}<ErrorAlert message={error} />{/if}
		{#if teachers.length}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each teachers as t (t.person_id)}
					<li class="flex items-center gap-2 px-3 py-1.5 text-sm">
						<span class="flex-1">{t.name}</span>
						<Button
							variant="ghost"
							size="icon-sm"
							aria-label={m.teachers_remove({ name: t.name })}
							onclick={() =>
								save(teachers.filter((x) => x.person_id !== t.person_id).map((x) => x.person_id))}
						>
							<XIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
		<PersonPicker id="teacher-add" label={m.teachers_add()} bind:person={picked} />
	</div>
</PageSection>
