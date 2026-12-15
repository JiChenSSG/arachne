extends SceneTree
## godot --path PROJECT -s /path/preview.gd -- INPUT.glb OUTPUT.png [res://shader.gdshader]

func _initialize() -> void:
	call_deferred("capture")

func capture() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() < 2 or DisplayServer.get_name() == "headless":
		push_error("Use a graphics display and pass -- INPUT.glb OUTPUT.png [shader [hidden nodes...]]")
		quit(1)
		return
	var doc := GLTFDocument.new()
	var state := GLTFState.new()
	if doc.append_from_file(args[0], state) != OK:
		quit(1)
		return
	var viewport := SubViewport.new()
	viewport.size = Vector2i(640, 640)
	viewport.own_world_3d = true
	viewport.msaa_3d = Viewport.MSAA_4X
	viewport.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(viewport)
	var model := doc.generate_scene(state)
	if not model:
		quit(1)
		return
	viewport.add_child(model)
	var mat: ShaderMaterial
	if args.size() >= 3:
		mat = ShaderMaterial.new()
		mat.shader = load(args[2])
		if not mat.shader:
			quit(1)
			return
	for i in range(3,args.size()):
		var hidden := model.find_child(args[i],true,false) as Node3D
		if not hidden:
			push_error("Unknown node: " + args[i])
			quit(1)
			return
		hidden.hide()
	var bounds := AABB()
	var meshes := model.find_children("*", "MeshInstance3D", true, false)
	if model is MeshInstance3D:
		meshes.append(model)
	for mesh in meshes:
		if mat:
			mesh.material_override = mat
		var box: AABB = mesh.global_transform * mesh.get_aabb()
		bounds = bounds.merge(box) if bounds.size != Vector3.ZERO else box
	if bounds.size == Vector3.ZERO:
		push_error("No geometry")
		quit(1)
		return
	var camera := Camera3D.new()
	camera.projection = Camera3D.PROJECTION_ORTHOGONAL
	camera.environment = Environment.new()
	camera.environment.background_mode = Environment.BG_COLOR
	camera.environment.background_color = Color("efe4d2")
	camera.environment.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	camera.environment.ambient_light_color = Color.WHITE
	camera.environment.ambient_light_energy = 0.65
	viewport.add_child(camera)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-54,-32,0)
	viewport.add_child(sun)
	var sheet := Image.create(1280,1280,false,Image.FORMAT_RGB8)
	var views := [Vector3(.58,.65,1), Vector3(0,.08,1), Vector3(-1,.4,-.65), Vector3(0,1,.001)]
	var center := bounds.get_center()
	var radius := bounds.size.length()
	camera.far = maxf(radius*5,10)
	for i in views.size():
		camera.position = center + views[i].normalized()*radius*2
		camera.look_at(center)
		var projected := camera.global_transform.affine_inverse() * bounds
		camera.size = maxf(projected.size.x,projected.size.y)*1.12
		for frame in 3:
			await RenderingServer.frame_post_draw
		var image := viewport.get_texture().get_image()
		image.convert(Image.FORMAT_RGB8)
		sheet.blit_rect(image,Rect2i(0,0,640,640),Vector2i(i%2,i>>1)*640)
	quit(sheet.save_png(args[1]))
