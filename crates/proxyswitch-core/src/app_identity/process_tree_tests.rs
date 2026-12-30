use super::*;
#[test]
fn host_process_stops_before_launcher_and_folder_organizer() {
    let mut procs = HashMap::new();
    let mut exes = HashMap::new();

    // 1. Arke.exe (100) -> wandacloud.exe (200) -> wandacloudCore.exe (300)
    procs.insert(
        100,
        ProcessEntry {
            parent_pid: 1,
            process_name: "Arke.exe".to_string(),
        },
    );
    procs.insert(
        200,
        ProcessEntry {
            parent_pid: 100,
            process_name: "wandacloud.exe".to_string(),
        },
    );
    procs.insert(
        300,
        ProcessEntry {
            parent_pid: 200,
            process_name: "wandacloudCore.exe".to_string(),
        },
    );
    exes.insert(100, r"C:\Program Files\Arke\Arke.exe".to_string());
    exes.insert(200, r"D:\VPN\wandacloud\wandacloud.exe".to_string());
    exes.insert(300, r"D:\VPN\wandacloud\wandacloudCore.exe".to_string());

    let (pid, name, exe) = find_host_process_with_lookup(
        300,
        "wandacloudCore.exe",
        exes.get(&300).cloned(),
        &procs,
        |p| exes.get(&p).cloned(),
    );
    assert_eq!(pid, 200);
    assert_eq!(name, "wandacloud.exe");
    assert_eq!(exe.as_deref(), Some(r"D:\VPN\wandacloud\wandacloud.exe"));

    // 2. Unlisted custom launcher SomeCustomFolderApp.exe -> wandacloud.exe -> wandacloudCore.exe
    procs.insert(
        101,
        ProcessEntry {
            parent_pid: 1,
            process_name: "SomeCustomFolderApp.exe".to_string(),
        },
    );
    procs.insert(
        201,
        ProcessEntry {
            parent_pid: 101,
            process_name: "wandacloud.exe".to_string(),
        },
    );
    procs.insert(
        301,
        ProcessEntry {
            parent_pid: 201,
            process_name: "wandacloudCore.exe".to_string(),
        },
    );
    exes.insert(
        101,
        r"D:\Apps\SomeCustomFolderApp\SomeCustomFolderApp.exe".to_string(),
    );
    exes.insert(201, r"D:\VPN\wandacloud\wandacloud.exe".to_string());
    exes.insert(301, r"D:\VPN\wandacloud\wandacloudCore.exe".to_string());

    let (pid2, name2, _) = find_host_process_with_lookup(
        301,
        "wandacloudCore.exe",
        exes.get(&301).cloned(),
        &procs,
        |p| exes.get(&p).cloned(),
    );
    assert_eq!(pid2, 201);
    assert_eq!(name2, "wandacloud.exe");

    // 3. Unlisted launcher directly spawning wandacloudCore.exe stays on core and strips suffix
    procs.insert(
        302,
        ProcessEntry {
            parent_pid: 101,
            process_name: "wandacloudCore.exe".to_string(),
        },
    );
    exes.insert(302, r"D:\Tools\wandacloudCore.exe".to_string());

    let (pid3, name3, exe3) = find_host_process_with_lookup(
        302,
        "wandacloudCore.exe",
        exes.get(&302).cloned(),
        &procs,
        |p| exes.get(&p).cloned(),
    );
    assert_eq!(pid3, 302);
    assert_eq!(name3, "wandacloudCore.exe");
    let (_, resolved_name, _) = resolve_software_identity(
        &name3,
        exe3.as_deref(),
        "wandacloudCore.exe",
        exe3.as_deref(),
        None,
        None,
        None,
    );
    assert_eq!(resolved_name, "wandacloud");
}

#[test]
fn host_process_supports_nested_cores_and_detached_sibling_gui() {
    let mut procs = HashMap::new();
    let mut exes = HashMap::new();

    // v2rayN.exe (D:\v2rayN\v2rayN.exe) -> xray.exe (D:\v2rayN\bin\xray\xray.exe)
    procs.insert(
        10,
        ProcessEntry {
            parent_pid: 1,
            process_name: "v2rayN.exe".to_string(),
        },
    );
    procs.insert(
        11,
        ProcessEntry {
            parent_pid: 10,
            process_name: "xray.exe".to_string(),
        },
    );
    exes.insert(10, r"D:\v2rayN\v2rayN.exe".to_string());
    exes.insert(11, r"D:\v2rayN\bin\xray\xray.exe".to_string());

    let (pid_v, name_v, _) =
        find_host_process_with_lookup(11, "xray.exe", exes.get(&11).cloned(), &procs, |p| {
            exes.get(&p).cloned()
        });
    assert_eq!(pid_v, 10);
    assert_eq!(name_v, "v2rayN.exe");

    // Service-detached core: services.exe (20) -> wandacloudCore.exe (22), sibling wandacloud.exe (21)
    procs.insert(
        20,
        ProcessEntry {
            parent_pid: 4,
            process_name: "services.exe".to_string(),
        },
    );
    procs.insert(
        21,
        ProcessEntry {
            parent_pid: 1,
            process_name: "wandacloud.exe".to_string(),
        },
    );
    procs.insert(
        22,
        ProcessEntry {
            parent_pid: 20,
            process_name: "wandacloudCore.exe".to_string(),
        },
    );
    exes.insert(
        21,
        r"C:\Program Files\wandacloud\wandacloud.exe".to_string(),
    );
    exes.insert(
        22,
        r"C:\Program Files\wandacloud\wandacloudCore.exe".to_string(),
    );

    let (pid_s, name_s, exe_s) = find_host_process_with_lookup(
        22,
        "wandacloudCore.exe",
        exes.get(&22).cloned(),
        &procs,
        |p| exes.get(&p).cloned(),
    );
    assert_eq!(pid_s, 21);
    assert_eq!(name_s, "wandacloud.exe");
    assert_eq!(
        exe_s.as_deref(),
        Some(r"C:\Program Files\wandacloud\wandacloud.exe")
    );
}
